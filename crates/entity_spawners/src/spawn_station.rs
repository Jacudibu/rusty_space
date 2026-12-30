use crate::orbit::create_orbit;
use bevy::log::error;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Commands, Name, Query};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    AutomaticTradeOrders, ConstantOrbit, ConstructionSite, ConstructionSiteStatus, DockingBay,
    FoundingDeadlines, InSector, NearbyStar, OnPlanet, Owner, SectorWithCelestials,
    SelectableEntity, SimulationScale, Station, StationExtensions, StationIcon, Sunlight,
    Workforce,
};
use common::constants;
use common::producers::{ColonyClimate, LocalConditions};
use common::simulation_time::SimulationTime;
use common::stock_planner::StockPlanner;
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use common::types::entity_wrappers::{CelestialEntity, ConstructionSiteEntity, StationEntity};
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentConstructionSiteId, PersistentFactionId, PersistentStationId,
};
use common::types::queued_module::QueuedModule;
use common::types::sector_position::SectorPosition;
use economy::PriceSetting;
use economy::{BuyOrderData, BuyOrders, Inventory, StockPlan};
use game_data::{
    BuildingCosts, ConstructableModuleId, ConstructableModules, ItemId, ItemManifest,
    PlanetClimateId, SPACEPORT_ID,
};
use persistence::data::OrbitSaveData;
use std::collections::BTreeMap;
use std::ops::Not;

/// Spawn Data for new Stations.
pub struct StationSpawnData {
    /// The persistent entity id for this station.
    pub id: PersistentStationId,
    /// The name station should have
    pub name: String,
    /// What it looks like. Shows whatever it sells by default.
    pub icon: StationIcon,
    /// The position at which this station should be spawned
    pub sector_position: SectorPosition,
    /// How it moves around the center of the sector, if there's anything to orbit around. Starts from its position if there's nothing specified.
    pub orbit: Option<OrbitSaveData>,
    /// If it's a colony, this is the planet it belongs to. Both of them need to have the same orbit.
    pub colony: Option<ColonySpawnData>,
    /// There's none until somebody decides what the station is going to consist of.
    pub construction_site: Option<ConstructionSiteSpawnData>,
    /// Determines how much this station is able to store, and how many ships can dock at it.
    pub extensions: StationExtensions,
    /// What's already stored in this station. If there's nothing specified, it will be filled with some mock data.
    pub inventory: Option<Vec<(ItemId, u32)>>,
    /// What this station should trade. If there's nothing specified, that depends on the modules it consists of.
    pub manual_trades: Option<StockPlan>,
    /// Production data for this Station.
    pub production: Option<ProductionFacility>,
    /// The shipyard component for this station.
    pub shipyard: Option<Shipyard>,
    /// Everyone who works on this station.
    pub workforce: Workforce,
    /// The owner of the entity.
    pub owner: PersistentFactionId,
}

impl StationSpawnData {
    /// Creates a new instance of [StationSpawnData] with defaults for all values which should only be set when loading save games.
    pub fn new(
        id: PersistentStationId,
        name: impl Into<String>,
        owner: PersistentFactionId,
        sector_position: SectorPosition,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            icon: StationIcon::default(),
            owner,
            sector_position,
            colony: None,
            construction_site: None,
            orbit: Default::default(),
            extensions: StationExtensions::default(),
            inventory: Default::default(),
            manual_trades: Default::default(),
            production: Default::default(),
            shipyard: Default::default(),
            workforce: Default::default(),
        }
    }
}

/// What makes a station on a planet different from the ones in space.
#[derive(Copy, Clone, Debug)]
pub struct ColonySpawnData {
    pub planet: CelestialEntity,
    pub climate: PlanetClimateId,
}

/// Spawn Data for new Construction Sites.
pub struct ConstructionSiteSpawnData {
    /// The [PersistentEntityId] our construction site will have.
    pub id: PersistentConstructionSiteId,
    /// The modules which should be built. This should never be empty.
    pub build_order: Vec<QueuedModule>,
    /// What's going to be torn down once these are done. Defaults to nothing.
    pub replaced_modules: BTreeMap<ConstructableModuleId, u32>,
    /// The current progress in building this site. Defaults to 0.
    pub current_progress: f32,
    /// The materials required to build this construction site.
    pub buys: BuyOrders,
    /// Calculated depending on current_progress.
    pub next_construction_step: usize,
    /// Calculated depending on current_progress.
    pub progress_until_next_step: f32,
    /// Only exists for new colonies. Defaults to None.
    pub founding: Option<FoundingDeadlines>,
    /// How expensive the first building in the build order is. None if this isn't on a planet.
    pub costs: Option<BuildingCosts>,
}

impl ConstructionSiteSpawnData {
    /// Validates the provided arguments and returns a new instance of [ConstructionSiteSpawnData].
    /// The current progress should only be above 0 when loading save games.
    pub fn new(
        id: PersistentConstructionSiteId,
        build_order: Vec<QueuedModule>,
        current_progress: f32,
        costs: Option<BuildingCosts>,
        modules: &ConstructableModules,
        item_manifest: &ItemManifest,
    ) -> Self {
        let next_construction_step = build_order
            .first()
            .and_then(|x| modules.get_with_costs(&x.module, costs))
            .map_or(0, |x| x.next_step_at_progress(current_progress));

        Self::at_construction_step(
            id,
            build_order,
            current_progress,
            next_construction_step,
            costs,
            modules,
            item_manifest,
        )
    }

    /// Same as [Self::new] for construction sites which have already consumed the materials for some steps.
    pub fn at_construction_step(
        id: PersistentConstructionSiteId,
        build_order: Vec<QueuedModule>,
        current_progress: f32,
        next_construction_step: usize,
        costs: Option<BuildingCosts>,
        modules: &ConstructableModules,
        item_manifest: &ItemManifest,
    ) -> Self {
        debug_assert!(
            build_order.is_empty().not(),
            "New ConstructionSite build_order should never be empty!"
        );

        let progress_until_next_step = build_order
            .first()
            .and_then(|x| modules.get_with_costs(&x.module, costs))
            .map_or(0.0, |x| {
                x.progress_required_for_step(next_construction_step)
            });

        let buys = create_buy_orders_for_remaining_materials(
            &build_order,
            next_construction_step,
            costs,
            modules,
            item_manifest,
        );

        Self {
            id,
            build_order,
            replaced_modules: BTreeMap::new(),
            current_progress,
            buys,
            next_construction_step,
            progress_until_next_step,
            founding: None,
            costs,
        }
    }

    /// Builds the first spaceport on a planet, which has to make some progress every now and then.
    pub fn for_new_colony(
        next_ids: &mut NextPersistentIds,
        climate: PlanetClimateId,
        modules: &ConstructableModules,
        item_manifest: &ItemManifest,
    ) -> Self {
        let spaceport = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
        let build_order = vec![next_ids.queued_module(spaceport)];
        let id = next_ids.construction_site();
        let costs = BuildingCosts {
            climate,
            existing_buildings: 0,
        };
        let site = Self::new(id, build_order, 0.0, Some(costs), modules, item_manifest);
        let missing_items = count_missing_items(&site.buys, &Inventory::new(u32::MAX));
        Self {
            founding: Some(FoundingDeadlines::new(missing_items)),
            ..site
        }
    }
}

/// How many items still have to be delivered, no matter which ones.
pub fn count_missing_items(buy_orders: &BuyOrders, inventory: &Inventory) -> u32 {
    let orders = buy_orders.orders.iter();
    let missing = orders.map(|(item, order)| {
        let stored = inventory.get(item).map_or(0, |x| x.current);
        order.buy_up_to.saturating_sub(stored)
    });
    missing.sum()
}

/// Creates orders for everything that's still required to finish the provided modules.
pub fn create_buy_orders_for_remaining_materials(
    build_order: &[QueuedModule],
    next_construction_step: usize,
    costs: Option<BuildingCosts>,
    modules: &ConstructableModules,
    item_manifest: &ItemManifest,
) -> BuyOrders {
    let mut remaining_materials = HashMap::<ItemId, u32>::new();
    for (index, queued_module) in build_order.iter().enumerate() {
        let costs = costs.map(|x| x.after(index as u32));
        let Some(module) = modules.get_with_costs(&queued_module.module, costs) else {
            error!("Unable to find module data for {queued_module:?}!");
            continue;
        };

        // Construction always happens in order, so only the first one might already be in progress
        let consumed_steps = if index == 0 {
            next_construction_step
        } else {
            0
        };
        for material in module
            .required_materials_per_step
            .iter()
            .skip(consumed_steps)
            .flatten()
        {
            *remaining_materials.entry(material.item_id).or_default() += material.amount;
        }
    }

    BuyOrders {
        orders: remaining_materials
            .into_iter()
            .map(|(id, amount)| {
                let price_setting = PriceSetting::UntilComplete(item_manifest[id].price.max);
                (
                    id,
                    BuyOrderData {
                        amount,
                        price: price_setting.calculate_price(0, amount),
                        buy_up_to: amount,
                        price_setting,
                    },
                )
            })
            .collect(),
    }
}

// TODO: Unit spawning should happen through events, piping all that data through is annoying...

/// Creates a new Station Entity with all the required bells and whistles attached.
#[allow(clippy::too_many_arguments)] // It's hopeless... :')
pub fn spawn_station(
    commands: &mut Commands,
    sectors: &Query<&SectorWithCelestials>,
    station_id_map: &mut StationIdMap,
    construction_site_id_map: &mut ConstructionSiteIdMap,
    stock_planner: &StockPlanner,
    modules: &ConstructableModules,
    simulation_time: &SimulationTime,
    data: StationSpawnData,
) -> StationEntity {
    let center_mass = sectors.get(data.sector_position.sector.into());
    let center_mass = center_mass.ok().map(|x| x.center_mass);
    let orbit = center_mass.map(|center_mass| {
        create_orbit(
            data.orbit,
            data.sector_position.local_position,
            &center_mass,
            simulation_time,
        )
    });
    let conditions = LocalConditions {
        // The distance never changes, so this is still the same after loading a save file
        sunlight: center_mass.zip(orbit).map(|(mass, orbit)| {
            Sunlight::new(NearbyStar {
                mass,
                distance: orbit.radius(),
            })
        }),
        climate: data.colony.map(|x| x.climate),
    };

    let has_manual_trades = data.manual_trades.is_some();
    let stock_plan = data.manual_trades.unwrap_or_else(|| {
        stock_planner.create_plan(
            data.production.as_ref(),
            data.shipyard.as_ref(),
            Some(&data.workforce),
            conditions,
            [],
        )
    });

    let entity = commands
        .spawn((
            Name::new(data.name.clone()),
            data.sector_position,
            SimulationScale::default(),
            Owner {
                faction_id: data.owner,
            },
            InSector::<Station>::new(data.sector_position.sector),
        ))
        .id();

    match data.colony {
        // Players select the planet instead
        Some(colony) => commands
            .entity(entity)
            .insert((OnPlanet::new(colony.planet), ColonyClimate(colony.climate))),
        None => commands.entity(entity).insert(SelectableEntity::Station),
    };

    let construction_site = data.construction_site.map(|construction_site| {
        spawn_construction_site(
            commands,
            construction_site_id_map,
            &data.name,
            data.sector_position,
            entity.into(),
            orbit,
            construction_site,
        )
    });

    let mut entity_commands = commands.entity(entity);
    entity_commands.insert(Station::new(data.id, construction_site));

    if let Some(docking_capacity) = data.extensions.docking_capacity(modules) {
        entity_commands.insert(DockingBay::from(docking_capacity));
    }

    let storage_capacity = data.extensions.storage_capacity(modules);
    let mut inventory = Inventory::new(storage_capacity);

    let stock = data.inventory.unwrap_or_else(|| {
        // TODO: Remove mock data
        stock_plan
            .mock_stock(storage_capacity, &stock_planner.items)
            .collect()
    });
    for (item, amount) in stock {
        inventory.add_item(item, amount, &stock_planner.items);
    }

    // There's always a reserve for launches from planets
    data.extensions.update_inventory(&mut inventory, modules);

    let (buy_orders, sell_orders) = stock_plan.apply(&mut inventory, &stock_planner.items);
    entity_commands.insert((buy_orders, sell_orders));
    if !has_manual_trades {
        entity_commands.insert(AutomaticTradeOrders);
    }

    if let Some(production) = data.production {
        entity_commands.insert(production);
    }

    if let Some(shipyard) = data.shipyard {
        entity_commands.insert(shipyard);
    }

    if let Some(sunlight) = conditions.sunlight {
        entity_commands.insert(sunlight);
    }

    if let Some(orbit) = orbit {
        entity_commands.insert(orbit);
    }

    entity_commands.insert((inventory, data.extensions, data.icon, data.workforce));
    station_id_map.insert(data.id, entity.into());
    entity.into()
}

pub fn construction_site_name(station_name: &str) -> String {
    format!("{station_name} (Construction Site)")
}

/// Spawns a construction site for the specified station entity.
/// That happens as soon as it's supposed to have additional modules, or if there already was one inside a save file.
#[allow(clippy::too_many_arguments)] // It's hopeless... :')
pub fn spawn_construction_site(
    commands: &mut Commands,
    construction_site_id_map: &mut ConstructionSiteIdMap,
    station_name: &str,
    sector_position: SectorPosition,
    station_entity: StationEntity,
    station_orbit: Option<ConstantOrbit>,
    data: ConstructionSiteSpawnData,
) -> ConstructionSiteEntity {
    let construction_site = ConstructionSite {
        id: data.id,
        station: station_entity,
        build_order: data.build_order,
        replaced_modules: data.replaced_modules,
        current_build_progress: data.current_progress,
        total_build_power_of_ships: 0,
        construction_ships: Default::default(),
        status: ConstructionSiteStatus::MissingBuilders,
        next_construction_step: data.next_construction_step,
        progress_until_next_step: data.progress_until_next_step,
        // The first spaceport is built by somebody from outside
        build_power_of_colony: match data.costs {
            Some(_) if data.founding.is_none() => constants::COLONY_BUILD_POWER,
            _ => 0,
        },
        costs: data.costs,
    };

    let entity = commands
        .spawn((
            Name::new(construction_site_name(station_name)),
            construction_site,
            InSector::<ConstructionSite>::new(sector_position.sector),
            sector_position,
            SimulationScale::default(),
            Inventory::new(u32::MAX),
            data.buys,
            // TODO: We don't really want to "dock" at construction sites, so this is not truly necessary
            DockingBay::new(
                constants::CONSTRUCTION_SITE_SHIP_CAPACITY,
                constants::SIMULTANEOUS_CONSTRUCTION_SITE_INTERACTIONS,
            ),
        ))
        .id();

    if let Some(founding) = data.founding {
        commands.entity(entity).insert(founding);
    }

    if let Some(orbit) = station_orbit {
        commands.entity(entity).insert(orbit);
    }

    let entity = ConstructionSiteEntity::from(entity);
    construction_site_id_map.insert(data.id, entity);
    entity
}
