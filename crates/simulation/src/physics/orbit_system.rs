use bevy::ecs::entity::{EntityHashMap, EntityHashSet};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With, Without};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{ConstantOrbit, IsDocked, Sector, SectorWithCelestials, Ship};
use common::sector_upgrades::SectorUpgrades;
use common::simulation_time::SimulationTime;
use common::types::map_layout::MapLayout;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;
use common::types::sector_position::SectorPosition;
use game_data::UpgradeEffect;

/// Ships aren't in orbit themselves, but some of their tasks need them to stay next to something that is.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct ShipsInSpace<'w, 's> {
    map_layout: Res<'w, MapLayout>,
    sectors: Query<'w, 's, &'static Sector>,
    ships: Query<
        'w,
        's,
        (&'static TaskQueue, &'static mut SectorPosition),
        (With<Ship>, Without<ConstantOrbit>, Without<IsDocked>),
    >,
}

/// Whatever a ship is working on or waiting for right now, without flying anywhere on its own.
fn stays_next_to(task_queue: &TaskQueue) -> Option<Entity> {
    match &task_queue.active_task()?.kind {
        TaskKind::AwaitingSignal { data } => Some(data.from.into()),
        TaskKind::Construct { data } => Some(data.target.into()),
        TaskKind::HarvestGas { data } => Some(data.target.into()),
        TaskKind::MineAsteroid { data } => Some(data.target.into()),
        _ => None,
    }
}

/// Everything moves around the center of its sector, unless an [upgrade](UpgradeEffect::StopOrbits) keeps it in place.
/// Ships move by the same distance as whatever they are working on or waiting for.
pub fn orbit_system(
    time: Res<SimulationTime>,
    orbit_directions: Res<PrecomputedOrbitDirections>,
    sectors: Query<Entity, With<SectorWithCelestials>>,
    upgrades: SectorUpgrades,
    mut orbits: Query<(&mut ConstantOrbit, &mut SectorPosition)>,
    mut ships: ShipsInSpace,
) {
    let locked_sectors: EntityHashSet = sectors
        .iter()
        .filter(|x| upgrades.is_active((*x).into(), UpgradeEffect::StopOrbits))
        .collect();

    let targets = ships.ships.iter().filter_map(|(x, _)| stays_next_to(x));
    let previous_positions: EntityHashMap<SectorPosition> = targets
        .filter_map(|target| Some((target, *orbits.get(target).ok()?.1)))
        .collect();

    orbits.par_iter_mut().for_each(|(mut orbit, mut position)| {
        let is_locked = locked_sectors.contains(&Entity::from(position.sector));
        if orbit.is_locked() != is_locked {
            orbit.set_locked(is_locked, &time);
        }
        position.local_position =
            orbit_directions.local_position(orbit.radius(), orbit.angle_at(&time));
    });

    for (task_queue, mut position) in &mut ships.ships {
        let Some(target) = stays_next_to(task_queue) else {
            continue;
        };
        let Some(previous) = previous_positions.get(&target) else {
            continue;
        };
        let (Ok((_, current)), Ok(sector)) = (
            orbits.get(target),
            ships.sectors.get(position.sector.into()),
        ) else {
            continue;
        };
        if position.sector != current.sector {
            continue;
        }

        let moved = position.local_position + current.local_position - previous.local_position;
        let layout = &ships.map_layout;
        position.local_position = match layout.is_within_sector(sector.size, moved) {
            true => moved,
            false => layout.closest_position_within_sector(sector.size, moved),
        };
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::{FixedUpdate, Vec2};
    use common::components::Station;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::PersistentFactionId;
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use test_utils::test_app::TestApp;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    #[test]
    fn stations_may_orbit_a_planet() {
        let mut universe = TestApp::default().with_one_tick_per_update();
        universe
            .sectors
            .add(Hex::ZERO)
            .with_celestial(SectorCelestialBuilder::new(
                CelestialKindSaveData::Terrestrial { ores: Vec::new() },
                Vec2::ZERO,
            ));
        let start = Vec2::new(200.0, 0.0);
        universe.stations.add(
            LocalHexPosition::new(Hex::ZERO, start),
            "Station",
            PersistentFactionId::next(),
        );

        let mut app = universe.build();
        app.add_systems(FixedUpdate, orbit_system);
        for _ in 0..100 {
            app.update();
        }

        let position = app
            .world_mut()
            .query_filtered::<&SectorPosition, With<Station>>()
            .single(app.world())
            .unwrap()
            .local_position;
        assert!(position.y > 0.0);
        assert!(position.distance(start) < 1.0);
    }
}
