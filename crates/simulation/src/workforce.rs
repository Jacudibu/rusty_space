use bevy::log::error;
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, Res};
use common::commands::SupplyWorkforceCommand;
use common::components::Workforce;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::constants::{HAPPINESS_CHANGE_PER_SECOND, TICKS_PER_SECOND};
use common::events::InventoryForProductionChangedEvent;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::workforce_demand::WorkforceDemand;
use economy::Inventory;
use game_data::ItemManifest;

/// The orders of the station have to be updated afterwards.
pub(crate) fn change_supplies(
    mut messages: MessageReader<SupplyWorkforceCommand>,
    mut stations: Query<&mut Workforce>,
) {
    for message in messages.read() {
        let Ok(mut workforce) = stations.get_mut(message.station.into()) else {
            error!("There's no workforce at {:?}!", message.station);
            continue;
        };
        if message.is_enabled {
            workforce.declined_supplies.remove(&message.item);
        } else {
            workforce.declined_supplies.insert(message.item);
            workforce.supplied_until.remove(&message.item);
        }
    }
}

/// Once per second is more than enough for something that changes this slowly.
pub(crate) fn is_time_to_update(simulation_time: Res<SimulationTime>) -> bool {
    simulation_time
        .tick()
        .is_multiple_of(TICKS_PER_SECOND as u32)
}

/// Workers use up supplies all the time, no matter whether there's anything to do.
/// The more of what they want is there, the happier they get.
#[allow(clippy::type_complexity)]
pub(crate) fn update_workforce(
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    demand: WorkforceDemand,
    mut stations: Query<(
        Entity,
        &mut Workforce,
        &mut Inventory,
        Option<&ProductionFacility>,
        Option<&Shipyard>,
    )>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let now = simulation_time.now();
    for (entity, mut workforce, mut inventory, production, shipyard) in &mut stations {
        let workers = demand.workers_of(production, shipyard);
        if workers.modules() == 0 {
            // Whoever gets hired next doesn't know anything about the good old times
            workforce.happiness = 0;
            workforce.supplied_until.clear();
            continue;
        }

        let mut has_used_something = false;
        for supply in workers.supplies() {
            let item = supply.item;
            if workforce.declined_supplies.contains(&item) {
                continue;
            }

            let previous = workforce.supplied_until.get(&item).copied();
            let mut supplied_until = previous.unwrap_or(SimulationTimestamp::from(now));
            while now.has_passed(supplied_until) && inventory.available_right_now(&item) > 0 {
                inventory.remove_item(item, 1, &items);
                supplied_until.add_milliseconds(supply.duration_per_unit());
                has_used_something = true;
            }

            if now.has_passed(supplied_until) {
                workforce.supplied_until.remove(&item);
            } else {
                workforce.supplied_until.insert(item, supplied_until);
            }
        }
        // Nobody misses what only the workers of a former module wanted
        workforce
            .supplied_until
            .retain(|item, _| workers.supplies().any(|x| x.item == *item));

        let supplies = workers.supplies();
        let supplies = supplies.filter(|x| workforce.is_supplied_with(&x.item));
        let target = workers.happiness_with(supplies);
        workforce.approach_happiness(target, HAPPINESS_CHANGE_PER_SECOND);

        if has_used_something {
            // There's some more space now, and the station might want to buy new supplies
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
        }
    }
}
