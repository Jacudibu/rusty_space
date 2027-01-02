use crate::production::production_kind::ProductionKind;
use crate::production::production_started_event::ProductionStartedEvent;
use crate::production::update_orders::update_orders;
use bevy::ecs::entity::EntityHashSet;
use bevy::log::error;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Added, Entity, MessageReader, MessageWriter, Or, Query, Res, With};
use common::components::Guns;
use common::components::production_facility::{ProductionFacility, RunningProductionQueueElement};
use common::components::shipyard::{OngoingShipConstructionOrder, Shipyard, ShipyardModule};
use common::components::{Sunlight, Workforce};
use common::events::InventoryForProductionChangedEvent;
use common::producers::{LocalConditions, LocalConditionsQuery, Producers};
use common::sector_ownership::SectorOwnership;
use common::sector_upgrades::SectorUpgrades;
use common::session_data::{FleetId, ShipConfiguration, ShipConfigurationManifest};
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{
    ItemId, ItemManifest, Milliseconds, RecipeElement, RecipeManifest, ShipyardModuleId,
    ShipyardModuleManifest, UpgradeEffect,
};
use std::cmp::Reverse;
use std::num::NonZeroU32;

/// Nobody might ever touch the inventory of a new station, yet it could already contain everything that's needed.
#[allow(clippy::type_complexity)]
pub fn start_production_in_new_facilities(
    new_facilities: Query<Entity, Or<(Added<ProductionFacility>, Added<Shipyard>)>>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    for entity in &new_facilities {
        inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_inventory_updates(
    simulation_time: Res<SimulationTime>,
    recipes: Res<RecipeManifest>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut event_reader: MessageReader<InventoryForProductionChangedEvent>,
    mut production_start_event_writer: MessageWriter<ProductionStartedEvent>,
    mut query: Query<
        (
            Option<&mut ProductionFacility>,
            Option<&mut Shipyard>,
            &mut Inventory,
            Option<&mut BuyOrders>,
            Option<&mut SellOrders>,
            &Workforce,
            LocalConditionsQuery,
            &SectorPosition,
        ),
        // Turrets don't produce anything, but they need more ammunition from time to time
        Or<(With<ProductionFacility>, With<Shipyard>, With<Guns>)>,
    >,
    item_manifest: Res<ItemManifest>,
    producers: Producers,
    shipyard_modules: Res<ShipyardModuleManifest>,
    ownership: SectorOwnership,
    upgrades: SectorUpgrades,
) {
    let now = simulation_time.now();
    let mut already_updated = EntityHashSet::default();

    for event in event_reader.read() {
        if !already_updated.insert(event.entity) {
            continue;
        }

        let has_power = ownership.has_power(event.entity.into());
        let Ok((
            production,
            shipyard,
            mut inventory,
            buy_orders,
            sell_orders,
            workforce,
            conditions,
            position,
        )) = query.get_mut(event.entity)
        else {
            continue;
        };

        let speed = 100 + upgrades.bonus(position.sector, UpgradeEffect::ProductionSpeed);
        if let Some(mut production) = production {
            loop {
                store_finished_yields(
                    &mut production,
                    &mut inventory,
                    &recipes,
                    &item_manifest,
                    now,
                );

                let has_started_anything = has_power
                    && start_item_production(
                        event.entity,
                        &mut production,
                        &mut inventory,
                        &recipes,
                        &item_manifest,
                        &producers,
                        workforce,
                        conditions.get(),
                        speed,
                        now,
                        &mut production_start_event_writer,
                    );
                if !has_started_anything {
                    break;
                }
                // That has used up some materials, so there might be enough space for further yields now.
            }
        }

        if has_power && let Some(mut shipyard) = shipyard {
            start_ship_production(
                event.entity,
                &mut shipyard,
                &mut inventory,
                &ship_configs,
                &item_manifest,
                &shipyard_modules,
                workforce,
                speed,
                now,
                &mut production_start_event_writer,
            );
        }

        update_orders(&inventory, buy_orders, sell_orders, &item_manifest);
    }
}

/// Moves the yields of finished production runs into the inventory.
/// If there isn't enough storage space, they have to wait and keep on blocking their module.
fn store_finished_yields(
    production: &mut ProductionFacility,
    inventory: &mut Inventory,
    recipes: &RecipeManifest,
    item_manifest: &ItemManifest,
    now: CurrentSimulationTimestamp,
) {
    for module in production.modules.values_mut() {
        module.running_recipes.retain(|run| {
            if now.has_not_passed(run.finished_at) {
                return true;
            }
            let Some(recipe) = recipes.get(&run.recipe) else {
                error!("Removing a finished production run with an unknown recipe!");
                return false;
            };
            if !inventory.has_enough_storage_for_yields(recipe, item_manifest) {
                return true;
            }

            for output in &recipe.output {
                inventory.add_item(output.item_id, output.amount, item_manifest);
            }
            false
        });
    }
}

/// Starts as many production runs as there are idle modules and materials. If there isn't enough for everyone, the most
/// advanced modules go first, since they get more out of it.
///
/// How happy the workers are and the additional speed from upgrades (in percent) only make a difference at the start, nobody gets
/// faster or slower later on. Sunlight never changes.
///
/// # Returns
/// Whether anything has been started.
#[allow(clippy::too_many_arguments)]
fn start_item_production(
    entity: Entity,
    production: &mut ProductionFacility,
    inventory: &mut Inventory,
    recipes: &RecipeManifest,
    item_manifest: &ItemManifest,
    producers: &Producers,
    workforce: &Workforce,
    conditions: LocalConditions,
    speed_of_sector: u32,
    now: CurrentSimulationTimestamp,
    production_start_event_writer: &mut MessageWriter<ProductionStartedEvent>,
) -> bool {
    let mut has_started_anything = false;
    let mut modules: Vec<_> = production.modules.iter_mut().collect();
    modules.sort_by_key(|(id, _)| Reverse(producers.tier_of(id)));
    for (id, module) in modules {
        let speed = producers.speed_of(id, conditions);
        while module.running_recipes.len() < module.amount as usize {
            let Some(next_queue_element) = module.queued_recipes.first() else {
                break;
            };
            let Some(recipe) = recipes.get(&next_queue_element.recipe) else {
                error!("Removing an unknown recipe from the production queue of {entity}!");
                module.queued_recipes.remove(0);
                continue;
            };

            if !has_all_required_materials(inventory, &recipe.input) {
                // TODO: Set some kind of status flag that we are missing ingredients
                break;
            }

            remove_materials(inventory, &recipe.input, item_manifest);

            let duration = Sunlight::duration_at(speed, workforce.speed_up(recipe.duration));
            let duration = Sunlight::duration_at(speed_of_sector, duration);
            let finished_at = now.add_milliseconds(duration);
            module.running_recipes.push(RunningProductionQueueElement {
                recipe: next_queue_element.recipe,
                started_at: now.into(),
                finished_at,
            });

            let queue_element = module.queued_recipes.remove(0);
            if queue_element.is_repeating {
                module.queued_recipes.push(queue_element);
            }

            production_start_event_writer.write(ProductionStartedEvent::new(
                entity,
                ProductionKind::Item(*id),
                finished_at,
            ));
            has_started_anything = true;
        }
    }
    has_started_anything
}

/// Starts building as many queued ships as there are idle modules and materials.
///
/// If something is missing for the next ship of an order, everything else it needs is kept until that arrives.
/// Orders behind it don't have to wait, but they may only use what's left.
#[allow(clippy::too_many_arguments)]
fn start_ship_production(
    entity: Entity,
    shipyard: &mut Shipyard,
    inventory: &mut Inventory,
    ship_configs: &ShipConfigurationManifest,
    item_manifest: &ItemManifest,
    definitions: &ShipyardModuleManifest,
    workforce: &Workforce,
    speed_of_sector: u32,
    now: CurrentSimulationTimestamp,
    production_start_event_writer: &mut MessageWriter<ProductionStartedEvent>,
) {
    let mut kept_materials = HashMap::<ItemId, u32>::default();
    let mut index = 0;
    while let Some(order) = shipyard.queue.get(index) {
        let template = order.template;
        let Some(module) = find_idle_module(shipyard, definitions) else {
            break;
        };

        let Some(configuration) = ship_configs.get_latest(&template) else {
            error!("Removing unknown ship {template:?} from the shipyard queue of {entity}!");
            shipyard.queue.remove(index);
            continue;
        };

        let materials = &configuration.computed_stats.required_materials;
        if !has_materials(inventory, materials, &kept_materials) {
            for material in materials {
                *kept_materials.entry(material.item_id).or_default() += material.amount;
            }
            index += 1;
            continue;
        }

        start_ship(
            entity,
            module,
            inventory,
            configuration,
            None,
            item_manifest,
            definitions,
            workforce,
            speed_of_sector,
            now,
            production_start_event_writer,
        );

        let order = &mut shipyard.queue[index];
        match NonZeroU32::new(order.amount.get() - 1) {
            Some(remaining) => order.amount = remaining,
            None => {
                shipyard.queue.remove(index);
            }
        }
    }
}

fn build_speed(id: &ShipyardModuleId, definitions: &ShipyardModuleManifest) -> u32 {
    definitions.get(id).map_or(100, |x| x.build_speed)
}

/// The fastest one goes first.
pub(super) fn find_idle_module<'a>(
    shipyard: &'a mut Shipyard,
    definitions: &ShipyardModuleManifest,
) -> Option<(ShipyardModuleId, &'a mut ShipyardModule)> {
    let modules = shipyard.modules.iter_mut();
    let idle_modules = modules.filter(|(_, x)| x.active.len() < x.amount as usize);
    let fastest_module = idle_modules.max_by_key(|(id, _)| build_speed(id, definitions));
    fastest_module.map(|(id, module)| (*id, module))
}

/// Whether all of them are there without touching what's kept for somebody else.
pub(super) fn has_materials(
    inventory: &Inventory,
    materials: &[RecipeElement],
    kept: &HashMap<ItemId, u32>,
) -> bool {
    materials.iter().all(|x| {
        let kept = kept.get(&x.item_id).copied().unwrap_or(0);
        let available = inventory.available_right_now(&x.item_id);
        available.saturating_sub(kept) >= x.amount
    })
}

/// All the materials have to be there.
#[allow(clippy::too_many_arguments)]
pub(super) fn start_ship(
    station: Entity,
    (module_id, module): (ShipyardModuleId, &mut ShipyardModule),
    inventory: &mut Inventory,
    configuration: &ShipConfiguration,
    fleet: Option<FleetId>,
    item_manifest: &ItemManifest,
    definitions: &ShipyardModuleManifest,
    workforce: &Workforce,
    speed_of_sector: u32,
    now: CurrentSimulationTimestamp,
    started_writer: &mut MessageWriter<ProductionStartedEvent>,
) {
    let stats = &configuration.computed_stats;
    remove_materials(inventory, &stats.required_materials, item_manifest);

    let build_speed = build_speed(&module_id, definitions);
    let build_time = stats.build_time * 100 / Milliseconds::from(build_speed);
    let finished_at = now.add_milliseconds(Sunlight::duration_at(
        speed_of_sector,
        workforce.speed_up(build_time),
    ));
    module.active.push(OngoingShipConstructionOrder {
        ship_config: configuration.id,
        fleet,
        finished_at,
    });
    started_writer.write(ProductionStartedEvent::new(
        station,
        ProductionKind::Shipyard(module_id),
        finished_at,
    ));
}

/// Tests if there are enough items in stock to start a production run
fn has_all_required_materials(inventory: &Inventory, input: &[RecipeElement]) -> bool {
    input.iter().all(|element| {
        inventory
            .get(&element.item_id)
            .is_some_and(|x| x.available_right_now() >= element.amount)
    })
}

/// Removes all ingredients for a recipe from this inventory
fn remove_materials(
    inventory: &mut Inventory,
    materials: &[RecipeElement],
    item_manifest: &ItemManifest,
) {
    for material in materials {
        inventory.remove_item(material.item_id, material.amount, item_manifest);
    }
}
