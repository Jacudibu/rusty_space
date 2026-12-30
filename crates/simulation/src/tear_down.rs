use crate::construction_sites::{StationComponents, StationComponentsItem};
use crate::production::production_kind::ProductionKind;
use crate::production::state::{GlobalProductionState, SingleProductionState};
use bevy::ecs::system::SystemParam;
use bevy::log::{error, warn};
use bevy::prelude::{Commands, MessageReader, MessageWriter, Query, Res, ResMut};
use common::commands::{SendSignalCommand, TearDownModuleCommand};
use common::components::Owner;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::events::StationModulesChangedEvent;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::SimulationTime;
use common::types::module_counts::ModuleCounts;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use economy::Inventory;
use game_data::{
    ConstructableModuleId, ConstructableModules, ItemManifest, ProductionModuleId, RecipeElement,
    RecipeManifest, ShipyardModuleId,
};
use std::num::NonZeroU32;

/// Everything that's needed to cancel whatever a module was working on.
#[derive(SystemParam)]
pub(crate) struct CancelledProduction<'w> {
    items: Res<'w, ItemManifest>,
    recipes: Res<'w, RecipeManifest>,
    ship_configs: Res<'w, ShipConfigurationManifest>,
    simulation_time: Res<'w, SimulationTime>,
    production_state: ResMut<'w, GlobalProductionState>,
    next_ids: ResMut<'w, NextPersistentIds>,
}

/// Removes modules, together with all the materials they were made of.
///
/// Everything else stays: Goods don't disappear just because there isn't enough space for them anymore, and neither do
/// docked ships.
pub(crate) fn tear_down_modules(
    mut commands: Commands,
    mut messages: MessageReader<TearDownModuleCommand>,
    mut stations: Query<(StationComponents, &Owner)>,
    modules: ConstructableModules,
    mut cancelled_production: CancelledProduction,
    mut modules_changed_writer: MessageWriter<StationModulesChangedEvent>,
    mut signal_writer: MessageWriter<SendSignalCommand>,
) {
    for message in messages.read() {
        let Ok((mut station, owner)) = stations.get_mut(message.station.into()) else {
            error!("Unable to tear down a module of {:?}!", message.station);
            continue;
        };

        // Somebody else might have been faster
        let counts = ModuleCounts::new(
            &station.extensions,
            station.production.as_deref(),
            station.shipyard.as_deref(),
        );
        if let Err(error) = counts.check_tear_down(&message.module) {
            warn!(
                "{:?} keeps its {:?}: {error}",
                message.station, message.module
            );
            continue;
        }

        match message.module {
            ConstructableModuleId::ProductionModule(id) => {
                tear_down_production(&mut commands, &mut station, id, &mut cancelled_production);
            }
            ConstructableModuleId::ShipyardModule(id) => {
                let owner = owner.faction_id;
                let cancelled_production = &mut cancelled_production;
                tear_down_shipyard(&mut commands, &mut station, id, owner, cancelled_production);
            }
            ConstructableModuleId::StorageModule(id) => {
                station.extensions.remove_storage_module(id);
                let capacity = station.extensions.storage_capacity(&modules);
                station.inventory.set_capacity(capacity);
            }
            // The check above has already refused that
            ConstructableModuleId::PlanetBuilding(_) => continue,
            ConstructableModuleId::DockingModule(id) => {
                station.extensions.remove_docking_module(id);
                if let Some(capacity) = station.extensions.docking_capacity(&modules)
                    && let Some(docking_bay) = &mut station.docking_bay
                {
                    docking_bay.set_capacity(capacity, &mut signal_writer);
                }
            }
        }

        modules_changed_writer.write(StationModulesChangedEvent {
            station: message.station,
        });
    }
}

/// Idle modules go first. If there are none, whatever was started last gets cancelled.
fn tear_down_production(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    id: ProductionModuleId,
    cancelled_production: &mut CancelledProduction,
) {
    let Some(production) = &mut station.production else {
        return;
    };
    let Some(module) = production.modules.get_mut(&id) else {
        return;
    };

    module.amount -= 1;
    if module.running_recipes.len() > module.amount as usize
        && let Some(run) = module.running_recipes.pop()
    {
        let CancelledProduction {
            items,
            recipes,
            simulation_time,
            production_state,
            ..
        } = cancelled_production;
        production_state.remove(&SingleProductionState {
            entity: station.entity,
            kind: ProductionKind::Item(id),
            finished_at: run.finished_at,
        });
        if let Some(recipe) = recipes.get(&run.recipe) {
            // Those which are already done were only waiting for some space
            let is_done = simulation_time.now().has_passed(run.finished_at);
            let goods = if is_done {
                &recipe.output
            } else {
                &recipe.input
            };
            store(&mut station.inventory, goods, items);
        }
    }

    if module.amount == 0 {
        production.modules.remove(&id);
    }
    if production.modules.is_empty() {
        commands
            .entity(station.entity)
            .remove::<ProductionFacility>();
    }
}

/// Idle modules go first. If there are none, the ship that was started last goes back to the front of the queue.
/// Nobody is able to build the ships inside the queue once the last shipyard module is gone, so it's gone as well.
fn tear_down_shipyard(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    id: ShipyardModuleId,
    owner: PersistentFactionId,
    cancelled_production: &mut CancelledProduction,
) {
    let Some(shipyard) = &mut station.shipyard else {
        return;
    };
    let Some(module) = shipyard.modules.get_mut(&id) else {
        return;
    };

    module.amount -= 1;
    let cancelled_ship = if module.active.len() > module.amount as usize {
        module.active.pop()
    } else {
        None
    };
    if module.amount == 0 {
        shipyard.modules.remove(&id);
    }

    if let Some(ship) = cancelled_ship {
        let CancelledProduction {
            items,
            ship_configs,
            production_state,
            next_ids,
            ..
        } = cancelled_production;
        production_state.remove(&SingleProductionState {
            entity: station.entity,
            kind: ProductionKind::Shipyard(id),
            finished_at: ship.finished_at,
        });
        if let Some(configuration) = ship_configs.get_by_id(&ship.ship_config) {
            let materials = &configuration.computed_stats.required_materials;
            store(&mut station.inventory, materials, items);
        }

        // The design might still belong to whoever owned the station when this ship was started
        let template = ship.ship_config.id;
        let is_ours = ship_configs
            .get_template(&template)
            .is_some_and(|x| x.owner == owner);
        if is_ours {
            let order = next_ids.ship_order(template, NonZeroU32::MIN);
            shipyard.queue.insert(0, order);
        }
    }

    if shipyard.modules.is_empty() {
        commands.entity(station.entity).remove::<Shipyard>();
    }
}

/// Never fails, even if there's not enough space.
fn store(inventory: &mut Inventory, goods: &[RecipeElement], items: &ItemManifest) {
    for element in goods {
        inventory.add_item(element.item_id, element.amount, items);
    }
}
