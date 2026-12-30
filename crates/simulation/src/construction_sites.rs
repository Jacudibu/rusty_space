use crate::build_orders::{change_modules, tear_down};
use crate::founding::{abandon_colonies, update_founding_deadlines};
use crate::stations::{change_station_icons, remove_empty_stations, rename_stations};
use crate::tear_down::tear_down_modules;
use crate::workforce::change_supplies;
use bevy::ecs::query::QueryData;
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    App, Commands, Entity, FixedUpdate, Has, IntoScheduleConfigs, Message, MessageReader,
    MessageWriter, Plugin, Query, Res, ResMut, Time, With, Without, error,
};
use common::commands::{
    ChangeModulesCommand, ChangeStationIconCommand, RemoveEmptyStationCommand,
    RenameStationCommand, SendSignalCommand, SupplyWorkforceCommand, TearDownModuleCommand,
};
use common::components::production_facility::{ProductionFacility, ProductionModule};
use common::components::shipyard::{Shipyard, ShipyardModule};
use common::components::{
    AutomaticTradeOrders, ConstructionSite, ConstructionSiteStatus, DockingBay, Station,
    StationExtensions, Workforce,
};
use common::events::{InventoryForProductionChangedEvent, StationModulesChangedEvent};
use common::producers::{LocalConditionsQuery, Producers};
use common::sector_ownership::SectorOwnership;
use common::stock_planner::StockPlanner;
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::ConstructionSiteIdMap;
use common::types::entity_wrappers::ConstructionSiteEntity;
use common::types::module_plan::is_any_queued;
use economy::{BuyOrders, Inventory, SellOrders, StockPlan, TradeOrder};
use game_data::{
    ConstructableModuleId, ConstructableModules, ConstructableSiteData, ItemId, ItemManifest,
    ProducerId,
};

pub struct ConstructionSiteUpdaterPlugin;

impl Plugin for ConstructionSiteUpdaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ConstructionFinishedEvent>()
            .add_message::<SendSignalCommand>()
            .add_message::<StationModulesChangedEvent>()
            .add_message::<ChangeModulesCommand>()
            .add_message::<ChangeStationIconCommand>()
            .add_message::<RenameStationCommand>()
            .add_message::<RemoveEmptyStationCommand>()
            .add_message::<TearDownModuleCommand>()
            .add_message::<SupplyWorkforceCommand>()
            .add_systems(
                FixedUpdate,
                (
                    // New construction sites are named after their station
                    rename_stations,
                    change_modules,
                    remove_empty_stations,
                    change_station_icons,
                    change_supplies,
                    construction_site_updater,
                    construction_site_finisher,
                    update_founding_deadlines,
                    abandon_colonies,
                    // Some modules are replaced as soon as others are finished. Nobody would remember that in the next tick
                    tear_down_modules,
                    update_trade_orders,
                )
                    .chain()
                    .in_set(SimulationSystems::Construction),
            );
    }
}

/// Sent whenever the first module within the build order of a construction site has been completed.
#[derive(Message)]
pub struct ConstructionFinishedEvent {
    pub entity: ConstructionSiteEntity,
}

#[allow(clippy::too_many_arguments)]
fn construction_site_updater(
    time: Res<Time>,
    mut all_construction_sites: Query<(
        Entity,
        &mut ConstructionSite,
        &mut Inventory,
        &mut BuyOrders,
    )>,
    mut station_inventories: Query<&mut Inventory, (With<Station>, Without<ConstructionSite>)>,
    modules: ConstructableModules,
    item_manifest: Res<ItemManifest>,
    ownership: SectorOwnership,
    mut event_writer: MessageWriter<ConstructionFinishedEvent>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let delta = time.delta_secs();

    for (entity, mut site, mut inventory, mut buy_orders) in all_construction_sites.iter_mut() {
        if !ownership.has_power(site.station) {
            site.status = ConstructionSiteStatus::NoPower;
            continue;
        }

        let Some(constructable_data) = site.current_module(&modules) else {
            error!("Construction Site {entity:?} doesn't have anything valid to build!");
            continue;
        };

        if !site.needs_ships()
            && let Ok(mut storage) = station_inventories.get_mut(site.station.into())
        {
            let has_used_any = use_own_materials(
                &site,
                &mut inventory,
                &mut storage,
                &constructable_data,
                &item_manifest,
            );
            if has_used_any {
                // It might also trade them
                let station = site.station.into();
                inventory_update_writer.write(InventoryForProductionChangedEvent::new(station));
            }
        }

        let is_finished = progress_construction(
            &mut site,
            &mut inventory,
            &mut buy_orders,
            &constructable_data,
            &item_manifest,
            delta,
        );

        if is_finished {
            event_writer.write(ConstructionFinishedEvent {
                entity: entity.into(),
            });
        }
    }
}

/// Colonies might already have some of the materials for the next step, so nobody needs to deliver them.
///
/// # Returns
/// Whether there were any.
fn use_own_materials(
    site: &ConstructionSite,
    site_inventory: &mut Inventory,
    storage: &mut Inventory,
    constructable_data: &ConstructableSiteData,
    item_manifest: &ItemManifest,
) -> bool {
    if site.current_build_progress < site.progress_until_next_step {
        return false;
    }
    let mut has_used_any = false;
    let materials = constructable_data.required_materials_per_step.iter();
    for material in materials
        .skip(site.next_construction_step)
        .take(1)
        .flatten()
    {
        let item = material.item_id;
        let missing = (material.amount).saturating_sub(site_inventory.available_right_now(&item));
        let amount = missing.min(storage.available_right_now(&item));
        if amount > 0 {
            storage.remove_item(item, amount, item_manifest);
            site_inventory.add_item(item, amount, item_manifest);
            has_used_any = true;
        }
    }
    has_used_any
}

/// Consumes materials and applies build power.
///
/// # Returns
/// true if the first module in the build order has been completed.
fn progress_construction(
    site: &mut ConstructionSite,
    inventory: &mut Inventory,
    buy_orders: &mut BuyOrders,
    constructable_data: &ConstructableSiteData,
    item_manifest: &ItemManifest,
    delta_seconds: f32,
) -> bool {
    if site.needs_ships() && site.construction_ships.is_empty() {
        // There's no need to consume any materials for as long as nobody is there to use them.
        site.status = ConstructionSiteStatus::MissingBuilders;
        return false;
    }

    if site.progress_until_next_step <= site.current_build_progress
        && let Some(materials) = constructable_data
            .required_materials_per_step
            .get(site.next_construction_step)
    {
        let mut missing_materials: Vec<ItemId> = materials
            .iter()
            .filter(|x| {
                inventory
                    .get(&x.item_id)
                    .is_none_or(|element| element.available_right_now() < x.amount)
            })
            .map(|x| x.item_id)
            .collect();

        if !missing_materials.is_empty() {
            missing_materials.sort();
            site.status = ConstructionSiteStatus::MissingMaterials(missing_materials);
            return false;
        }

        for material in materials {
            inventory.remove_item(material.item_id, material.amount, item_manifest);
            if let Some(order) = buy_orders.orders.get_mut(&material.item_id) {
                order.buy_up_to = order.buy_up_to.saturating_sub(material.amount);
            }
        }
        buy_orders.update(inventory, item_manifest);

        site.next_construction_step += 1;
        site.progress_until_next_step =
            constructable_data.progress_required_for_step(site.next_construction_step);
    }

    let new_progress =
        site.current_build_progress + site.total_build_power() as f32 * delta_seconds;
    site.current_build_progress = new_progress.min(site.progress_until_next_step);
    site.status = ConstructionSiteStatus::Ok;

    let required_build_power = constructable_data.required_build_power as f32;
    if site.current_build_progress < required_build_power {
        return false;
    }

    // Excess build power overflows into the next module, which starts from scratch otherwise.
    site.current_build_progress -= required_build_power;
    site.next_construction_step = 0;
    site.progress_until_next_step = 0.0;
    true
}

/// Everything about a station that may be changed by its modules.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct StationComponents {
    pub entity: Entity,
    station: &'static mut Station,
    pub extensions: &'static mut StationExtensions,
    pub inventory: &'static mut Inventory,
    pub docking_bay: Option<&'static mut DockingBay>,
    pub production: Option<&'static mut ProductionFacility>,
    pub shipyard: Option<&'static mut Shipyard>,
}

impl StationComponentsItem<'_, '_> {
    pub fn construction_site(&self) -> Option<ConstructionSiteEntity> {
        self.station.construction_site
    }
}

#[allow(clippy::too_many_arguments)]
fn construction_site_finisher(
    mut commands: Commands,
    mut events: MessageReader<ConstructionFinishedEvent>,
    mut all_construction_sites: Query<(&mut ConstructionSite, &Inventory), Without<Station>>,
    mut all_stations: Query<StationComponents>,
    mut construction_site_id_map: ResMut<ConstructionSiteIdMap>,
    mut modules_changed_writer: MessageWriter<StationModulesChangedEvent>,
    mut tear_down_writer: MessageWriter<TearDownModuleCommand>,
    mut signal_writer: MessageWriter<SendSignalCommand>,
    producers: Producers,
    modules: ConstructableModules,
    item_manifest: Res<ItemManifest>,
) {
    let mut despawned_sites = HashSet::new();

    for event in events.read() {
        if despawned_sites.contains(&event.entity) {
            continue;
        }

        let Ok((mut construction_site, site_inventory)) =
            all_construction_sites.get_mut(event.entity.into())
        else {
            error!("Finished Construction Site {:?} is gone!", event.entity);
            continue;
        };

        if construction_site.build_order.is_empty() {
            error!(
                "Construction Site {:?} didn't contain any construction modules!",
                event.entity
            );
            continue;
        }
        let finished_module = construction_site.build_order.remove(0).module;
        let station_entity = Entity::from(construction_site.station);

        match all_stations.get_mut(station_entity) {
            Ok(mut station) => {
                add_module_to_station(
                    &mut commands,
                    &mut station,
                    finished_module,
                    &producers,
                    &modules,
                    &mut signal_writer,
                );
                modules_changed_writer.write(StationModulesChangedEvent {
                    station: construction_site.station,
                });

                let site = &mut *construction_site;
                site.costs = site.costs.map(|x| x.after(1));
                let still_needed = |module: &ConstructableModuleId| {
                    is_any_queued(&site.build_order, module, |x| modules.kind(x))
                };
                let replaced = std::mem::take(&mut site.replaced_modules);
                let (still_needed, replaced) = replaced
                    .into_iter()
                    .partition(|(module, _)| still_needed(module));
                site.replaced_modules = still_needed;
                tear_down(&mut tear_down_writer, site.station, replaced);

                if construction_site.build_order.is_empty() {
                    station.station.construction_site = None;

                    // Ships which are still working on this will notice that it's gone.
                    remove_construction_site(
                        &mut commands,
                        &mut construction_site_id_map,
                        event.entity,
                        site_inventory,
                        &mut station.inventory,
                        &item_manifest,
                    );
                    despawned_sites.insert(event.entity);
                }
            }
            Err(_) => {
                error!("Construction Site {:?} lost its station!", event.entity);
                construction_site_id_map.remove_by_entity(&event.entity);
                commands.entity(event.entity.into()).despawn();
                despawned_sites.insert(event.entity);
            }
        }
    }
}

/// Removes a construction site that isn't needed anymore. Materials which haven't been used are handed over to the station.
pub(crate) fn remove_construction_site(
    commands: &mut Commands,
    construction_site_id_map: &mut ConstructionSiteIdMap,
    construction_site: ConstructionSiteEntity,
    construction_site_inventory: &Inventory,
    station_inventory: &mut Inventory,
    item_manifest: &ItemManifest,
) {
    for (item_id, element) in construction_site_inventory.inventory() {
        if element.current > 0 {
            station_inventory.add_item(*item_id, element.current, item_manifest);
        }
    }

    construction_site_id_map.remove_by_entity(&construction_site);
    commands.entity(construction_site.into()).despawn();
}

fn add_module_to_station(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    module: ConstructableModuleId,
    producers: &Producers,
    modules: &ConstructableModules,
    signal_writer: &mut MessageWriter<SendSignalCommand>,
) {
    let entity = station.entity;
    match module {
        ConstructableModuleId::ProductionModule(id) => {
            add_producer(commands, station, ProducerId::Module(id), producers);
        }
        ConstructableModuleId::ShipyardModule(id) => {
            if let Some(shipyard) = &mut station.shipyard {
                shipyard
                    .modules
                    .entry(id)
                    .and_modify(|x| x.amount += 1)
                    .or_insert_with(ShipyardModule::default);
            } else {
                commands.entity(entity).insert(Shipyard {
                    modules: [(id, ShipyardModule::default())].into(),
                    queue: Default::default(),
                });
            }
        }
        ConstructableModuleId::StorageModule(id) => {
            station.extensions.add_storage_module(id);
            (station.extensions).update_inventory(&mut station.inventory, modules);
        }
        ConstructableModuleId::PlanetBuilding(id) => {
            let Some(building) = modules.planet_buildings.get(&id) else {
                error!("Station {entity} was supposed to receive an unknown building: {id:?}");
                return;
            };
            if building.kind.is_extension() {
                station.extensions.add_building(id);
                (station.extensions).update_inventory(&mut station.inventory, modules);
                add_docking_capacity(commands, station, modules, signal_writer);
            }
            if building.kind.recipe().is_some() {
                add_producer(commands, station, ProducerId::Building(id), producers);
            }
        }
        ConstructableModuleId::DockingModule(id) => {
            station.extensions.add_docking_module(id);
            add_docking_capacity(commands, station, modules, signal_writer);
        }
    }
}

fn add_producer(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    id: ProducerId,
    producers: &Producers,
) {
    let entity = station.entity;
    let recipes = producers.recipes_of(&id);
    if recipes.is_empty() {
        error!("Station {entity} was supposed to receive an unknown module: {id:?}");
        return;
    }

    if let Some(production) = &mut station.production {
        production
            .modules
            .entry(id)
            .and_modify(|x| x.amount += 1)
            .or_insert_with(|| ProductionModule::new(recipes));
    } else {
        commands.entity(entity).insert(ProductionFacility {
            modules: [(id, ProductionModule::new(recipes))].into(),
        });
    }
}

fn add_docking_capacity(
    commands: &mut Commands,
    station: &mut StationComponentsItem,
    modules: &ConstructableModules,
    signal_writer: &mut MessageWriter<SendSignalCommand>,
) {
    let Some(capacity) = station.extensions.docking_capacity(modules) else {
        return;
    };
    if let Some(docking_bay) = &mut station.docking_bay {
        docking_bay.set_capacity(capacity, signal_writer);
    } else {
        let entity = station.entity;
        commands.entity(entity).insert(DockingBay::from(capacity));
    }
}

/// Stations start to buy and sell whatever is required to keep their current set of modules running, and everyone inside happy.
#[allow(clippy::type_complexity)]
fn update_trade_orders(
    mut changed_modules: MessageReader<StationModulesChangedEvent>,
    mut changed_supplies: MessageReader<SupplyWorkforceCommand>,
    mut stations: Query<(
        Option<&ProductionFacility>,
        Option<&Shipyard>,
        &Workforce,
        LocalConditionsQuery,
        &mut Inventory,
        &mut BuyOrders,
        &mut SellOrders,
        Has<AutomaticTradeOrders>,
    )>,
    stock_planner: StockPlanner,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let changed_modules = changed_modules.read().map(|x| x.station);
    let changed_supplies = changed_supplies.read().map(|x| x.station);
    for station in changed_modules.chain(changed_supplies) {
        let station = Entity::from(station);

        if let Ok((
            production,
            shipyard,
            workforce,
            conditions,
            mut inventory,
            mut buys,
            mut sells,
            is_automatic,
        )) = stations.get_mut(station)
        {
            let items = &stock_planner.items;
            if is_automatic {
                (*buys, *sells) = stock_planner
                    .create_plan(production, shipyard, Some(workforce), conditions.get(), [])
                    .apply(&mut inventory, items);
            } else {
                // Someone decided what should be traded, so this may only change how much space there is for it.
                let trades = (
                    buys.orders().keys().copied(),
                    sells.orders().keys().copied(),
                );
                StockPlan::from_trades(trades.0, trades.1).limit_storage(&mut inventory, items);
                buys.update(&inventory, items);
                sells.update(&inventory, items);
            }
        }

        // New modules might be able to start right away
        inventory_update_writer.write(InventoryForProductionChangedEvent::new(station));
    }
}
