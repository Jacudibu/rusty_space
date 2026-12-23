use crate::production::production_kind::ProductionKind;
use crate::production::production_started_event::ProductionStartedEvent;
use crate::production::update_orders::update_orders;
use bevy::ecs::entity::EntityHashSet;
use bevy::log::error;
use bevy::prelude::{Added, Entity, MessageReader, MessageWriter, Or, Query, Res, With};
use common::components::production_facility::{ProductionFacility, RunningProductionQueueElement};
use common::components::shipyard::{OngoingShipConstructionOrder, Shipyard};
use common::events::InventoryUpdateForProductionMessage;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ItemManifest, RecipeElement, RecipeManifest};

/// Nobody might ever touch the inventory of a new station, yet it could already contain everything that's needed.
#[allow(clippy::type_complexity)]
pub fn start_production_in_new_facilities(
    new_facilities: Query<Entity, Or<(Added<ProductionFacility>, Added<Shipyard>)>>,
    mut inventory_update_writer: MessageWriter<InventoryUpdateForProductionMessage>,
) {
    for entity in &new_facilities {
        inventory_update_writer.write(InventoryUpdateForProductionMessage::new(entity));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_inventory_updates(
    simulation_time: Res<SimulationTime>,
    recipes: Res<RecipeManifest>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut event_reader: MessageReader<InventoryUpdateForProductionMessage>,
    mut production_start_event_writer: MessageWriter<ProductionStartedEvent>,
    mut query: Query<
        (
            Option<&mut ProductionFacility>,
            Option<&mut Shipyard>,
            &mut Inventory,
            Option<&mut BuyOrders>,
            Option<&mut SellOrders>,
        ),
        Or<(With<ProductionFacility>, With<Shipyard>)>,
    >,
    item_manifest: Res<ItemManifest>,
) {
    let now = simulation_time.now();
    let mut already_updated = EntityHashSet::default();

    for event in event_reader.read() {
        if !already_updated.insert(event.entity) {
            continue;
        }

        let Ok((production, shipyard, mut inventory, buy_orders, sell_orders)) =
            query.get_mut(event.entity)
        else {
            continue;
        };

        if let Some(mut production) = production {
            loop {
                store_finished_yields(
                    &mut production,
                    &mut inventory,
                    &recipes,
                    &item_manifest,
                    now,
                );

                let has_started_anything = start_item_production(
                    event.entity,
                    &mut production,
                    &mut inventory,
                    &recipes,
                    &item_manifest,
                    now,
                    &mut production_start_event_writer,
                );
                if !has_started_anything {
                    break;
                }
                // That has used up some materials, so there might be enough space for further yields now.
            }
        }

        if let Some(mut shipyard) = shipyard {
            start_ship_production(
                event.entity,
                &mut shipyard,
                &mut inventory,
                &ship_configs,
                &item_manifest,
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
            let Some(recipe) = recipes.get_by_ref(&run.recipe) else {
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

/// Starts as many production runs as there are idle modules and materials.
///
/// # Returns
/// Whether anything has been started.
fn start_item_production(
    entity: Entity,
    production: &mut ProductionFacility,
    inventory: &mut Inventory,
    recipes: &RecipeManifest,
    item_manifest: &ItemManifest,
    now: CurrentSimulationTimestamp,
    production_start_event_writer: &mut MessageWriter<ProductionStartedEvent>,
) -> bool {
    let mut has_started_anything = false;
    for (id, module) in production.modules.iter_mut() {
        while module.running_recipes.len() < module.amount as usize {
            let Some(next_queue_element) = module.queued_recipes.first() else {
                break;
            };
            let Some(recipe) = recipes.get_by_ref(&next_queue_element.recipe) else {
                error!("Removing an unknown recipe from the production queue of {entity}!");
                module.queued_recipes.remove(0);
                continue;
            };

            if !has_all_required_materials(inventory, &recipe.input) {
                // TODO: Set some kind of status flag that we are missing ingredients
                break;
            }

            remove_materials(inventory, &recipe.input, item_manifest);

            let finished_at = now.add_milliseconds(recipe.duration);
            module.running_recipes.push(RunningProductionQueueElement {
                recipe: recipe.id,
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
/// Ships which aren't affordable right now don't block the ones that are queued behind them.
fn start_ship_production(
    entity: Entity,
    shipyard: &mut Shipyard,
    inventory: &mut Inventory,
    ship_configs: &ShipConfigurationManifest,
    item_manifest: &ItemManifest,
    now: CurrentSimulationTimestamp,
    production_start_event_writer: &mut MessageWriter<ProductionStartedEvent>,
) {
    let mut index = 0;
    while let Some(ship_config) = shipyard.queue.get(index).copied() {
        let Some((module_id, module)) = shipyard
            .modules
            .iter_mut()
            .find(|(_, module)| module.active.len() < module.amount as usize)
        else {
            break;
        };

        let Some(configuration) = ship_configs.get_by_id(&ship_config) else {
            error!("Removing unknown ship {ship_config:?} from the shipyard queue of {entity}!");
            shipyard.queue.remove(index);
            continue;
        };

        let materials = &configuration.computed_stats.required_materials;
        if !has_all_required_materials(inventory, materials) {
            index += 1;
            continue;
        }

        remove_materials(inventory, materials, item_manifest);

        let finished_at = now.add_milliseconds(configuration.computed_stats.build_time);
        module.active.push(OngoingShipConstructionOrder {
            ship_config,
            finished_at,
        });
        production_start_event_writer.write(ProductionStartedEvent::new(
            entity,
            ProductionKind::Shipyard(*module_id),
            finished_at,
        ));
        shipyard.queue.remove(index);
    }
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
