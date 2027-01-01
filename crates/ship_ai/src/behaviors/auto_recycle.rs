use crate::utility::assignments::Assignments;
use crate::utility::danger::DangerSearch;
use crate::utility::idle_ships::IdleShips;
use crate::utility::recycling_stations::{
    RecyclingStation, RecyclingStations, find_closest_station, is_within_reach,
};
use crate::utility::tractor_beams::TowingEngines;
use bevy::prelude::{Commands, Entity, MessageWriter, Query, Res, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Owner, PulledBy, TuggedBy, Wreck};
use common::simulation_time::SimulationTime;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::StationIdMap;
use common::types::entity_wrappers::{SectorEntity, ShipEntity};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::AutoRecycleBehavior;
use common::types::ship_tasks::RecycleWreck;
use navigation::Distances;

/// Wrecks that aren't attached to any tractor beam yet, neither that of a ship nor that of a station.
type FreeWrecks<'w, 's> =
    Query<'w, 's, (Entity, &'static Wreck), (Without<TuggedBy>, Without<PulledBy>)>;

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut ships: IdleShips<AutoRecycleBehavior>,
    task_queues: Query<(Entity, &TaskQueue)>,
    wrecks: FreeWrecks,
    stations: RecyclingStations,
    station_ids: Res<StationIdMap>,
    owners: Query<&Owner>,
    danger: DangerSearch,
    engines: TowingEngines,
    mut distances: Distances,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let ships = ships.take_due();
    if ships.is_empty() {
        return;
    }

    let mut recyclers = Assignments::from_tasks(task_queues, |_, task| match task {
        TaskKind::RecycleWreck { data } => Some((data.wreck.into(), 1)),
        _ => None,
    });
    let danger = danger.find();

    for ship in ships {
        let Ok(owner) = owners.get(ship.entity) else {
            continue;
        };
        let assigned_station = ship.behavior.station;
        if let Some(id) = assigned_station {
            let station = station_ids.get_entity(&id);
            let owner_of_station = station.and_then(|x| owners.get((*x).into()).ok());
            if owner_of_station.is_none_or(|x| x.faction_id != owner.faction_id) {
                // It's up to the owner to come up with something else
                BehaviorBuilder::HoldPosition.build_and_replace_component(
                    commands.entity(ship.entity),
                    simulation_time.now().into(),
                );
                continue;
            }
        }

        let is_safe = |sector| !danger.threatens(owner.faction_id, sector);
        let all_stations: Vec<_> = stations.available_to(ship.entity.into()).collect();
        let stations = all_stations
            .iter()
            .filter(|(id, _, _)| assigned_station.is_none_or(|x| x == *id))
            .filter(|(_, _, position)| is_safe(position.sector));
        let stations: Vec<_> = stations.copied().collect();

        let Some(task) = distances.position_of(ship.entity).and_then(|position| {
            find_wreck(
                ship.entity.into(),
                position,
                &wrecks,
                &all_stations,
                &stations,
                &recyclers,
                is_safe,
                &engines,
                &mut distances,
            )
        }) else {
            continue;
        };

        recyclers.add(task.wreck, 1);
        task_writer.write(InsertTaskIntoQueueCommand {
            entity: ship.entity,
            task: task.into(),
            insertion_mode: TaskInsertionMode::Append,
        });
    }
}

/// Every wreck goes to the station that's the closest to it. Ships choose whichever wreck gets there first, and the way to the
/// station takes longer if it's a heavy one.
#[must_use]
#[allow(clippy::too_many_arguments)]
fn find_wreck(
    ship: ShipEntity,
    position: SectorPosition,
    wrecks: &FreeWrecks,
    all_stations: &[RecyclingStation],
    stations: &[RecyclingStation],
    recyclers: &Assignments,
    is_safe: impl Fn(SectorEntity) -> bool,
    engines: &TowingEngines,
    distances: &mut Distances,
) -> Option<RecycleWreck> {
    if stations.is_empty() {
        return None;
    }
    let speed = engines.get(ship, None)?.max_speed;
    wrecks
        .iter()
        .filter(|(entity, _)| recyclers.get(*entity) == 0)
        .filter_map(|(entity, wreck)| {
            let wreck_position = distances.position_of(entity)?;
            // Otherwise, ships with different stations would steal their wrecks from each other
            if !is_safe(wreck_position.sector) || is_within_reach(all_stations, &wreck_position) {
                return None;
            }
            let way_to_wreck = distances.between(position, wreck_position)?;
            let (way_to_station, station) =
                find_closest_station(stations, wreck_position, distances)?;
            let speed_with_wreck = engines.get(ship, Some(entity.into()))?.max_speed;
            let slowdown = speed / speed_with_wreck;
            let cost = way_to_wreck as f32 + way_to_station as f32 * slowdown;
            Some(((cost as u64, wreck.id()), entity, station))
        })
        .min_by_key(|(key, ..)| *key)
        .map(|(_, wreck, station)| RecycleWreck::new(wreck.into(), station))
}
