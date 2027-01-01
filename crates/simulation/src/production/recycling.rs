use crate::production::update_orders::update_orders;
use bevy::prelude::{Entity, Has, MessageWriter, Query, Res};
use common::components::{
    AutomaticTradeOrders, RecyclingRun, Station, StationExtensions, WreckRecycling,
};
use common::events::InventoryForProductionChangedEvent;
use common::sector_ownership::SectorOwnership;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest, RecyclingModuleManifest};
use std::cmp::Reverse;

/// Takes wrecks apart, a few items at a time. Every step needs energy cells, which are used up as soon as it starts.
#[allow(clippy::type_complexity)]
pub fn recycle_wrecks(
    simulation_time: Res<SimulationTime>,
    mut stations: Query<(
        Entity,
        &Station,
        &StationExtensions,
        &mut WreckRecycling,
        &mut Inventory,
        &mut BuyOrders,
        &mut SellOrders,
        Has<AutomaticTradeOrders>,
    )>,
    items: Res<ItemManifest>,
    modules: Res<RecyclingModuleManifest>,
    ownership: SectorOwnership,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let now = simulation_time.now();

    let busy_stations = stations.iter_mut().filter(|x| !x.3.is_idle());
    let mut busy_stations: Vec<_> = busy_stations.collect();
    busy_stations.sort_unstable_by_key(|x| x.1.id());

    for station in busy_stations {
        let (
            entity,
            _,
            extensions,
            mut recycling,
            mut inventory,
            buy_orders,
            mut sell_orders,
            is_automatic,
        ) = station;

        let mut has_changed = false;
        if (recycling.runs.iter()).any(|x| now.has_passed(x.finished_at)) {
            has_changed |= store_recycled_items(&mut recycling, &mut inventory, &items, now);
        }
        if !recycling.wrecks.is_empty() && ownership.has_power(entity.into()) {
            has_changed |= start_recycling(
                &mut recycling,
                &mut inventory,
                extensions,
                &items,
                &modules,
                now,
            );
        }
        if !has_changed {
            continue;
        }

        if is_automatic {
            sell_orders.add_leftovers(&inventory, &items);
        }
        update_orders(&inventory, Some(buy_orders), Some(sell_orders), &items);
        inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
    }
}

/// Whatever doesn't fit into the storage has to wait, and blocks its module until then. Returns whether anything was stored.
fn store_recycled_items(
    recycling: &mut WreckRecycling,
    inventory: &mut Inventory,
    items: &ItemManifest,
    now: CurrentSimulationTimestamp,
) -> bool {
    let mut has_changed = false;
    for run in &mut recycling.runs {
        if now.has_not_passed(run.finished_at) {
            continue;
        }
        run.items.retain(|item, amount| {
            let stored = inventory.remaining_space_for(item, items).min(*amount);
            if stored > 0 {
                inventory.add_item(*item, stored, items);
                *amount -= stored;
                has_changed = true;
            }
            *amount > 0
        });
    }
    (recycling.runs).retain(|x| !x.items.is_empty() || now.has_not_passed(x.finished_at));
    has_changed
}

/// The most advanced modules go first, just like everywhere else. Returns whether any of them has started.
fn start_recycling(
    recycling: &mut WreckRecycling,
    inventory: &mut Inventory,
    extensions: &StationExtensions,
    items: &ItemManifest,
    modules: &RecyclingModuleManifest,
    now: CurrentSimulationTimestamp,
) -> bool {
    let installed = (extensions.recycling_modules.iter())
        .filter_map(|(id, amount)| Some((*id, *amount as usize, modules.get(id)?)));
    let mut installed: Vec<_> = installed.collect();
    installed.sort_by_key(|(id, _, module)| (Reverse(module.tier), *id));

    let mut has_started = false;
    for (id, amount, module) in installed {
        while recycling.running(&id) < amount
            && !recycling.wrecks.is_empty()
            && inventory.available_right_now(&ENERGY_CELL_ITEM_ID) >= module.energy_cells
        {
            inventory.remove_item(ENERGY_CELL_ITEM_ID, module.energy_cells, items);
            let run = RecyclingRun {
                module: id,
                finished_at: now.add_milliseconds(module.duration),
                items: recycling.take_items(module.items),
            };
            recycling.runs.push(run);
            has_started = true;
        }
    }
    has_started
}
