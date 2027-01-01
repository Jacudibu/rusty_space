use crate::construction_sites::{StationComponents, StationComponentsItem};
use crate::production::production_kind::ProductionKind;
use crate::production::state::{GlobalProductionState, SingleProductionState};
use bevy::ecs::system::SystemParam;
use bevy::log::{error, warn};
use bevy::prelude::{Commands, MessageReader, MessageWriter, Query, Res, ResMut, Without};
use common::commands::{SendSignalCommand, TearDownModuleCommand};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{ConstructionSite, Owner, Station};
use common::events::StationModulesChangedEvent;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::SimulationTime;
use common::types::module_counts::ModuleCounts;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use economy::{BuyOrders, Inventory, TradeOrder};
use entity_spawners::spawn_station::create_buy_orders_for_remaining_materials;
use game_data::{
    ConstructableModuleId, ConstructableModules, ENERGY_CELL_ITEM_ID, ItemManifest, ProducerId,
    RecipeElement, RecipeManifest, RecyclingModuleId, ShipyardModuleId,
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
#[allow(clippy::too_many_arguments)]
pub(crate) fn tear_down_modules(
    mut commands: Commands,
    mut messages: MessageReader<TearDownModuleCommand>,
    mut stations: Query<(StationComponents, &Owner)>,
    modules: ConstructableModules,
    mut cancelled_production: CancelledProduction,
    mut construction_costs: ConstructionCosts,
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
                let id = ProducerId::Module(id);
                tear_down_production(&mut commands, &mut station, id, &mut cancelled_production);
            }
            ConstructableModuleId::ShipyardModule(id) => {
                let owner = owner.faction_id;
                let cancelled_production = &mut cancelled_production;
                tear_down_shipyard(&mut commands, &mut station, id, owner, cancelled_production);
            }
            ConstructableModuleId::StorageModule(id) => {
                station.extensions.remove_storage_module(id);
                update_capacities(&mut station, &modules, &mut signal_writer);
            }
            ConstructableModuleId::PlanetBuilding(id) => {
                if station.extensions.buildings.contains_key(&id) {
                    station.extensions.remove_building(id);
                    update_capacities(&mut station, &modules, &mut signal_writer);
                } else {
                    let id = ProducerId::Building(id);
                    tear_down_production(
                        &mut commands,
                        &mut station,
                        id,
                        &mut cancelled_production,
                    );
                }
                construction_costs.reduce(&station, &modules);
            }
            ConstructableModuleId::DockingModule(id) => {
                station.extensions.remove_docking_module(id);
                update_capacities(&mut station, &modules, &mut signal_writer);
            }
            ConstructableModuleId::DefenseModule(id) => {
                station.extensions.remove_defense_module(id);
            }
            ConstructableModuleId::RecyclingModule(id) => {
                tear_down_recycling(&mut station, id, &modules, &cancelled_production);
            }
        }

        modules_changed_writer.write(StationModulesChangedEvent {
            station: message.station,
        });
    }
}

/// There's nothing to do if they are still the same.
fn update_capacities(
    station: &mut StationComponentsItem,
    modules: &ConstructableModules,
    signal_writer: &mut MessageWriter<SendSignalCommand>,
) {
    let capacity = station.extensions.storage_capacity(modules);
    station.inventory.set_capacity(capacity);
    if let Some(capacity) = station.extensions.docking_capacity(modules)
        && let Some(docking_bay) = &mut station.docking_bay
    {
        docking_bay.set_capacity(capacity, signal_writer);
    }
}

/// Fewer buildings on a planet make all the others cheaper.
#[derive(SystemParam)]
pub(crate) struct ConstructionCosts<'w, 's> {
    sites: Query<
        'w,
        's,
        (
            &'static mut ConstructionSite,
            &'static mut BuyOrders,
            &'static Inventory,
        ),
        Without<Station>,
    >,
    items: Res<'w, ItemManifest>,
}

impl ConstructionCosts<'_, '_> {
    fn reduce(&mut self, station: &StationComponentsItem, modules: &ConstructableModules) {
        let site = station.construction_site();
        let Some((mut site, mut buy_orders, inventory)) =
            site.and_then(|x| self.sites.get_mut(x.into()).ok())
        else {
            return;
        };
        let Some(costs) = &mut site.costs else {
            return;
        };
        costs.existing_buildings = costs.existing_buildings.saturating_sub(1);
        *buy_orders = create_buy_orders_for_remaining_materials(
            site.repairs.as_ref(),
            &site.build_order,
            site.costs,
            modules,
            &self.items,
        );
        buy_orders.update(inventory, &self.items);
    }
}

/// Idle modules go first. If there are none, whatever was started last gets cancelled.
fn tear_down_production(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    id: ProducerId,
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
/// Unless it was requested by a fleet, because it has never been part of the queue.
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
        // Fleets are going to request it somewhere else
        if is_ours && ship.fleet.is_none() {
            let order = next_ids.ship_order(template, NonZeroU32::MIN);
            shipyard.queue.insert(0, order);
        }
    }

    if shipyard.modules.is_empty() {
        commands.entity(station.entity).remove::<Shipyard>();
    }
}

/// Idle modules go first. If there are none, whatever was started last goes back into the wreck, which has to wait until there's
/// another module for it.
fn tear_down_recycling(
    station: &mut StationComponentsItem,
    id: RecyclingModuleId,
    modules: &ConstructableModules,
    cancelled_production: &CancelledProduction,
) {
    station.extensions.remove_recycling_module(id);
    let amount = station.extensions.recycling_modules.get(&id);
    let amount = amount.copied().unwrap_or_default() as usize;
    if station.recycling.running(&id) <= amount {
        return;
    }
    let index = station.recycling.runs.iter().rposition(|x| x.module == id);
    let Some(run) = index.map(|x| station.recycling.runs.remove(x)) else {
        return;
    };

    let CancelledProduction {
        items,
        simulation_time,
        ..
    } = cancelled_production;
    if simulation_time.now().has_passed(run.finished_at) {
        // These were only waiting for some space
        for (item, amount) in run.items {
            station.inventory.add_item(item, amount, items);
        }
        return;
    }
    station.recycling.wrecks.push_front(run.items);
    if let Some(module) = modules.recycling_modules.get(&id) {
        let energy = module.energy_cells;
        (station.inventory).add_item(ENERGY_CELL_ITEM_ID, energy, items);
    }
}

/// Never fails, even if there's not enough space.
fn store(inventory: &mut Inventory, goods: &[RecipeElement], items: &ItemManifest) {
    for element in goods {
        inventory.add_item(element.item_id, element.amount, items);
    }
}
