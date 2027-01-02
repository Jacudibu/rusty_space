//! Shipyards don't need any orders to replace what fleets have lost.

use crate::production::inventory_update_event::{find_idle_module, has_materials, start_ship};
use crate::production::production_started_event::ProductionStartedEvent;
use crate::production::update_orders::update_orders;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, Res};
use common::commands::SupplyFleetsCommand;
use common::components::ship_behavior::ShipBehavior;
use common::components::shipyard::Shipyard;
use common::components::{Owner, Ship, Station, Workforce};
use common::sector_ownership::SectorOwnership;
use common::sector_upgrades::SectorUpgrades;
use common::session_data::{FleetRequests, FleetStrengths, Fleets, ShipConfigurationManifest};
use common::simulation_time::SimulationTime;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ItemId, ItemManifest, ShipyardModuleManifest, UpgradeEffect};

pub fn change_supply(
    mut messages: MessageReader<SupplyFleetsCommand>,
    mut shipyards: Query<&mut Shipyard>,
) {
    for message in messages.read() {
        if let Ok(mut shipyard) = shipyards.get_mut(message.station.into()) {
            shipyard.is_supplying_fleets = message.is_enabled;
        }
    }
}

/// Every module without anything else to do starts with the most urgent ship.
///
/// Orders of players always come first, so the materials for them aren't touched. If something is missing for the most urgent
/// ship, the others may only use what's left as well. Otherwise, large ships would have to wait forever.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn build_ships_for_fleets(
    fleets: Res<Fleets>,
    ships: Query<(&Ship, &ShipBehavior<FleetBehavior>)>,
    mut shipyards: Query<(
        Entity,
        &Station,
        &Owner,
        &mut Shipyard,
        &mut Inventory,
        Option<&mut BuyOrders>,
        Option<&mut SellOrders>,
        &Workforce,
        &SectorPosition,
    )>,
    templates: Res<ShipConfigurationManifest>,
    items: Res<ItemManifest>,
    definitions: Res<ShipyardModuleManifest>,
    ownership: SectorOwnership,
    upgrades: SectorUpgrades,
    simulation_time: Res<SimulationTime>,
    mut started_writer: MessageWriter<ProductionStartedEvent>,
) {
    let mut strengths = FleetStrengths::default();
    for (ship, behavior) in &ships {
        strengths.add(behavior.fleet, ship.config_id().id);
    }
    for (_, _, _, shipyard, ..) in &shipyards {
        for (fleet, ship) in shipyard.ships_for_fleets() {
            strengths.add(fleet, ship);
        }
    }
    let mut requests = FleetRequests::new(&fleets, &strengths);
    if requests.is_empty() {
        return;
    }

    let now = simulation_time.now();
    let mut sorted: Vec<_> = shipyards.iter_mut().collect();
    sorted.sort_unstable_by_key(|x| x.1.id());
    for (
        entity,
        _,
        owner,
        mut shipyard,
        mut inventory,
        buy_orders,
        sell_orders,
        workforce,
        position,
    ) in sorted
    {
        if !shipyard.is_supplying_fleets || !ownership.has_power(entity.into()) {
            continue;
        }

        let mut kept_materials = HashMap::<ItemId, u32>::default();
        let mut keep = |template| {
            let configuration = templates.get_latest(template).into_iter();
            for x in configuration.flat_map(|x| &x.computed_stats.required_materials) {
                *kept_materials.entry(x.item_id).or_default() += x.amount;
            }
        };
        shipyard.queue.iter().for_each(|x| keep(&x.template));

        let speed = 100 + upgrades.bonus(position.sector, UpgradeEffect::ProductionSpeed);
        let mut unaffordable = HashSet::new();
        let mut has_started_anything = false;
        while let Some(module) = find_idle_module(&mut shipyard, &definitions) {
            let next = requests.next(|faction, _, template| {
                faction == owner.faction_id
                    && !unaffordable.contains(&template)
                    && (templates.get_template(&template))
                        .is_some_and(|x| x.is_available_to(faction) && x.latest().is_armed())
            });
            let Some((fleet, template)) = next else {
                break;
            };
            let Some(configuration) = templates.get_latest(&template) else {
                break;
            };
            let materials = &configuration.computed_stats.required_materials;
            if !has_materials(&inventory, materials, &kept_materials) {
                unaffordable.insert(template);
                for x in materials {
                    *kept_materials.entry(x.item_id).or_default() += x.amount;
                }
                continue;
            }

            start_ship(
                entity,
                module,
                &mut inventory,
                configuration,
                Some(fleet),
                &items,
                &definitions,
                workforce,
                speed,
                now,
                &mut started_writer,
            );
            requests.fulfill(fleet, template);
            has_started_anything = true;
        }
        if has_started_anything {
            update_orders(&inventory, buy_orders, sell_orders, &items);
        }
    }
}
