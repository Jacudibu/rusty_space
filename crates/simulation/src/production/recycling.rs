use crate::production::update_orders::update_orders;
use crate::wrecks::is_waiting_for_ships;
use bevy::prelude::{Commands, Entity, Has, MessageWriter, Mut, Query, Res, ResMut, With, Without};
use common::components::{AutomaticTradeOrders, PulledBy, RecyclingStep, Station, Wreck};
use common::constants;
use common::events::InventoryForProductionChangedEvent;
use common::sector_ownership::SectorOwnership;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::WreckIdMap;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ENERGY_CELL_ITEM_ID, ItemId, ItemManifest, RecyclingModuleManifest};
use std::cmp::Reverse;

/// Wrecks don't move anymore once they've arrived, so this only needs to make up for rounding.
const TOLERANCE: f32 = 1.0;

/// Takes wrecks apart, a few items at a time. Every step needs energy cells, which are used up as soon as it starts.
///
/// Everything stays inside the wreck until the station has stored it, so nothing is lost if it can't be finished.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn recycle_wrecks(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut wrecks: Query<
        (
            Entity,
            &mut Wreck,
            &mut PulledBy,
            &SectorPosition,
            &mut Inventory,
            &mut SellOrders,
        ),
        Without<Station>,
    >,
    mut stations: Query<
        (
            &Station,
            &SectorPosition,
            &mut Inventory,
            &mut BuyOrders,
            &mut SellOrders,
            Has<AutomaticTradeOrders>,
        ),
        With<Station>,
    >,
    items: Res<ItemManifest>,
    modules: Res<RecyclingModuleManifest>,
    ownership: SectorOwnership,
    mut wreck_id_map: ResMut<WreckIdMap>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let now = simulation_time.now();

    let wrecks = wrecks.iter_mut().filter_map(|x| {
        let station = stations.get(x.2.station.into()).ok()?.0.id;
        let module = modules.get(&x.2.module)?;
        // The most advanced modules go first, just like everywhere else
        Some(((station, Reverse(module.tier), x.1.id()), module, x))
    });
    let mut wrecks: Vec<_> = wrecks.collect();
    wrecks.sort_unstable_by_key(|(key, ..)| *key);

    let mut changed_stations = Vec::new();
    for (_, module, wreck) in wrecks {
        let (entity, mut wreck, mut pulled_by, position, mut cargo, mut offers) = wreck;
        let station_entity = Entity::from(pulled_by.station);
        let Ok((_, position_of_station, mut inventory, ..)) = stations.get_mut(station_entity)
        else {
            continue;
        };

        if let Some(mut step) = pulled_by.step {
            if now.has_not_passed(step.finished_at) {
                continue;
            }
            let stored = store_items(&mut wreck, &mut cargo, &mut inventory, step.items, &items);
            if stored > 0 {
                offers.give_away(&cargo, &items);
                changed_stations.push(station_entity);
                step.items -= stored;
                pulled_by.step = Some(step);
            }
            if step.items > 0 && has_items(&wreck, &cargo) {
                continue;
            }
            pulled_by.step = None;
        }

        let range = constants::DISTANCE_TO_RECYCLED_WRECKS + TOLERANCE;
        if !position.is_within(position_of_station, range) {
            continue;
        }
        if !has_items(&wreck, &cargo) {
            if is_waiting_for_ships(&wreck, &cargo) {
                // Somebody is going to pick up the rest, and the module doesn't need to wait for that
                commands.entity(entity).remove::<PulledBy>();
            } else {
                wreck_id_map.remove_by_entity(&entity.into());
                commands.entity(entity).despawn();
            }
            continue;
        }
        if ownership.has_power(pulled_by.station)
            && inventory.available_right_now(&ENERGY_CELL_ITEM_ID) >= module.energy_cells
        {
            inventory.remove_item(ENERGY_CELL_ITEM_ID, module.energy_cells, &items);
            changed_stations.push(station_entity);
            pulled_by.step = Some(RecyclingStep {
                finished_at: now.add_milliseconds(module.duration),
                items: module.items,
            });
        }
    }

    // All wrecks of the same station are next to each other
    changed_stations.dedup();
    for entity in changed_stations {
        let Ok((_, _, inventory, buy_orders, mut sell_orders, is_automatic)) =
            stations.get_mut(entity)
        else {
            continue;
        };
        if is_automatic {
            sell_orders.add_leftovers(&inventory, &items);
        }
        update_orders(&inventory, Some(buy_orders), Some(sell_orders), &items);
        inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
    }
}

/// Whether there's anything left that hasn't been promised to a ship.
fn has_items(wreck: &Wreck, cargo: &Inventory) -> bool {
    let mut cargo = cargo.inventory().values();
    !wreck.parts().is_empty() || cargo.any(|x| x.available_right_now() > 0)
}

/// Returns how many items were moved into the station. Might be less than requested, if there isn't enough space or if there's
/// nothing left.
fn store_items(
    wreck: &mut Mut<Wreck>,
    cargo: &mut Mut<Inventory>,
    station: &mut Inventory,
    amount: u32,
    items: &ItemManifest,
) -> u32 {
    let mut remaining = amount;
    let mut store = |item: ItemId, available: u32| {
        let space = station.remaining_space_for(&item, items);
        let stored = remaining.min(available).min(space);
        if stored > 0 {
            station.add_item(item, stored, items);
            remaining -= stored;
        }
        stored
    };

    for (item, available) in wreck.parts().clone() {
        let stored = store(item, available);
        if stored > 0 {
            wreck.remove_part(item, stored);
        }
    }
    let mut available: Vec<_> = (cargo.inventory().iter())
        .map(|(item, x)| (*item, x.available_right_now()))
        .collect();
    available.sort_unstable();
    for (item, available) in available {
        let stored = store(item, available);
        if stored > 0 {
            cargo.remove_item(item, stored, items);
        }
    }
    amount - remaining
}
