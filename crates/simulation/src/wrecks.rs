//! Some destroyed ships leave a wreck behind, which stays in space until a station pulls it in and takes it apart, see
//! docs/design/map.md. `production::recycling` is responsible for the latter.

use crate::cargo_crates;
use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, Query, Res, ResMut, With,
    Without, in_state, on_message,
};
use common::components::{PulledBy, Station, StationExtensions, TuggedBy, Wreck};
use common::constants;
use common::events::ShipBecameAWreckEvent;
use common::sector_ownership::SectorOwnership;
use common::simulation_time::SimulationTime;
use common::states::SimulationState;
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::WreckIdMap;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use economy::Inventory;
use entity_spawners::spawn_wreck::spawn_wreck;
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest, RecyclingModuleId, RecyclingModuleManifest};
use std::cmp::Reverse;

pub struct WreckPlugin;
impl Plugin for WreckPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShipBecameAWreckEvent>().add_systems(
            FixedUpdate,
            (
                spawn_wrecks.run_if(on_message::<ShipBecameAWreckEvent>),
                attach_to_stations,
            )
                .chain()
                .after(cargo_crates::despawn_empty_crates)
                .run_if(in_state(SimulationState::Running))
                .in_set(SimulationSystems::CargoCrates),
        );
    }
}

fn spawn_wrecks(
    mut commands: Commands,
    mut messages: MessageReader<ShipBecameAWreckEvent>,
    items: Res<ItemManifest>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut wreck_id_map: ResMut<WreckIdMap>,
) {
    for message in messages.read() {
        spawn_wreck(
            &mut commands,
            &mut wreck_id_map,
            &items,
            next_ids.wreck(),
            message.config_id,
            message.position,
            message.rotation,
            message.parts.clone(),
            message.items.iter().copied(),
        );
    }
}

/// A station with at least one recycling module.
struct RecyclingStation {
    id: PersistentStationId,
    entity: StationEntity,
    position: SectorPosition,
    /// Without any power, there's nobody who pulls in anything.
    has_power: bool,
    /// How many modules there are of each kind, without those that already have a wreck. The most advanced ones come first.
    free_modules: Vec<(RecyclingModuleId, u32)>,
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct RecyclingStations<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static StationExtensions,
            &'static SectorPosition,
        ),
    >,
    ownership: SectorOwnership<'w, 's>,
    modules: Res<'w, RecyclingModuleManifest>,
}

impl RecyclingStations<'_, '_> {
    fn find_all(&self) -> Vec<RecyclingStation> {
        let stations = self.stations.iter();
        let stations =
            stations.filter(|(_, _, extensions, _)| !extensions.recycling_modules.is_empty());
        let stations = stations.map(|(entity, station, extensions, position)| {
            let modules = extensions.recycling_modules.iter();
            let mut free_modules: Vec<_> = modules.map(|(id, amount)| (*id, *amount)).collect();
            free_modules
                .sort_by_key(|(id, _)| (Reverse(self.modules.get(id).map(|x| x.tier)), *id));
            RecyclingStation {
                id: station.id,
                entity: entity.into(),
                position: *position,
                has_power: self.ownership.has_power(entity.into()),
                free_modules,
            }
        });
        stations.collect()
    }
}

/// Every module has its own tractor beam, which pulls in one wreck after another. It doesn't matter how they got there, as long
/// as they aren't attached to a ship.
///
/// If the station is destroyed, or loses its module or its power, wrecks stay wherever they are.
#[allow(clippy::type_complexity)]
fn attach_to_stations(
    mut commands: Commands,
    wrecks: Query<
        (
            Entity,
            &Wreck,
            &Inventory,
            &SectorPosition,
            Option<&PulledBy>,
        ),
        Without<TuggedBy>,
    >,
    stations: RecyclingStations,
    mut inventories: Query<&mut Inventory, (With<Station>, Without<Wreck>)>,
    items: Res<ItemManifest>,
    simulation_time: Res<SimulationTime>,
) {
    if wrecks.is_empty() {
        return;
    }
    let mut all_stations = stations.find_all();

    let attached = wrecks.iter().filter_map(|(entity, wreck, _, _, x)| {
        x.map(|pulled_by| (pulled_by.step.is_none(), wreck.id(), entity, pulled_by))
    });
    // If there aren't enough modules anymore, whatever has been started first gets finished
    let mut attached: Vec<_> = attached.collect();
    attached.sort_unstable_by_key(|(is_waiting, id, ..)| (*is_waiting, *id));
    for (_, _, wreck, pulled_by) in attached {
        let station = all_stations
            .iter_mut()
            .find(|x| x.entity == pulled_by.station);
        let has_power = station.as_ref().is_some_and(|x| x.has_power);
        let module = station.and_then(|x| {
            let mut modules = x.free_modules.iter_mut();
            modules.find(|(id, amount)| *id == pulled_by.module && *amount > 0)
        });
        if let Some((_, amount)) = module {
            // It's the same for production: Nothing new gets started without power, but everything else gets finished
            if has_power || pulled_by.step.is_some() {
                *amount -= 1;
                continue;
            }
        } else if let Some(step) = pulled_by.step
            && simulation_time.now().has_not_passed(step.finished_at)
            && let Ok(mut inventory) = inventories.get_mut(pulled_by.station.into())
            && let Some(module) = stations.modules.get(&pulled_by.module)
        {
            inventory.add_item(ENERGY_CELL_ITEM_ID, module.energy_cells, &items);
        }
        commands.entity(wreck).remove::<PulledBy>();
    }

    all_stations.retain(|x| x.has_power && x.free_modules.iter().any(|(_, amount)| *amount > 0));
    if all_stations.is_empty() {
        return;
    }

    // The closest ones go first
    let mut candidates = Vec::new();
    for (entity, wreck, inventory, position, pulled_by) in &wrecks {
        if pulled_by.is_some() || is_waiting_for_ships(wreck, inventory) {
            continue;
        }
        for (index, station) in all_stations.iter().enumerate() {
            if position.is_within(&station.position, constants::TRACTOR_BEAM_RANGE_OF_STATIONS) {
                let distance =
                    (position.local_position).distance_squared(station.position.local_position);
                candidates.push((distance, wreck.id(), station.id, entity, index));
            }
        }
    }
    candidates.sort_unstable_by(|a, b| {
        let order = a.0.total_cmp(&b.0);
        order.then_with(|| (a.1, a.2).cmp(&(b.1, b.2)))
    });
    let mut already_attached = EntityHashSet::default();
    for (_, _, _, wreck, index) in candidates {
        let station = &mut all_stations[index];
        let mut modules = station.free_modules.iter_mut();
        let Some((module, amount)) = modules.find(|(_, amount)| *amount > 0) else {
            continue;
        };
        if !already_attached.insert(wreck) {
            continue;
        }
        *amount -= 1;
        commands.entity(wreck).insert(PulledBy {
            station: station.entity,
            module: *module,
            step: None,
        });
    }
}

/// There's still something inside, but all of it has been promised to ships that are going to pick it up.
pub(crate) fn is_waiting_for_ships(wreck: &Wreck, inventory: &Inventory) -> bool {
    let mut cargo = inventory.inventory().values().filter(|x| x.current > 0);
    wreck.parts().is_empty()
        && cargo.clone().next().is_some()
        && cargo.all(|x| x.available_right_now() == 0)
}
