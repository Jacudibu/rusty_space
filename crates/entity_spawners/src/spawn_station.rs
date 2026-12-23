use bevy::log::error;
use bevy::math::Vec2;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Commands, Name, Query, Sprite, Transform, Vec3};
use bevy::sprite::Anchor;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    AutomaticTradeOrders, ConstantOrbit, ConstructionSite, ConstructionSiteStatus, DockingBay,
    Owner, Sector, SectorWithCelestials, SelectableEntity, Station, StationExtensions,
};
use common::constants;
use common::simulation_transform::SimulationScale;
use common::simulation_transform::SimulationTransform;
use common::stock_planner::StockPlanner;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use common::types::entity_wrappers::{ConstructionSiteEntity, StationEntity};
use common::types::persistent_entity_id::{
    PersistentConstructionSiteId, PersistentFactionId, PersistentStationId,
};
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_position::SectorPosition;
use common::types::sprite_handles::SpriteHandles;
use economy::PriceSetting;
use economy::{BuyOrderData, BuyOrders, Inventory, StockPlan, StockUsage};
use game_data::{ConstructableModuleId, ConstructableModules, ItemId, ItemManifest};
use std::ops::Not;

/// Spawn Data for new Stations.
pub struct StationSpawnData {
    /// The persistent entity id for this station.
    pub id: PersistentStationId,
    /// The name station should have
    pub name: String,
    /// The position at which this station should be spawned
    pub sector_position: SectorPosition,
    /// Unless we are loading a save file, new stations should always spawn with a construction site.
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
    /// The owner of the entity.
    pub owner: PersistentFactionId,
}

impl StationSpawnData {
    /// Creates a new instance of [StationSpawnData] with defaults for all values which should only be set when loading save games.
    pub fn new(
        name: impl Into<String>,
        owner: PersistentFactionId,
        construction_site: ConstructionSiteSpawnData,
        sector_position: SectorPosition,
    ) -> Self {
        Self {
            id: PersistentStationId::next(),
            name: name.into(),
            owner,
            sector_position,
            construction_site: construction_site.into(),
            extensions: StationExtensions::default(),
            inventory: Default::default(),
            manual_trades: Default::default(),
            production: Default::default(),
            shipyard: Default::default(),
        }
    }
}

/// Spawn Data for new Construction Sites.
pub struct ConstructionSiteSpawnData {
    /// The [PersistentEntityId] our construction site will have. Defaults to the next available id.
    pub id: PersistentConstructionSiteId,
    /// The modules which should be built. This should never be empty.
    pub build_order: Vec<ConstructableModuleId>,
    /// The current progress in building this site. Defaults to 0.
    pub current_progress: f32,
    /// The materials required to build this construction site.
    pub buys: BuyOrders,
    /// Calculated depending on current_progress.
    pub next_construction_step: usize,
    /// Calculated depending on current_progress.
    pub progress_until_next_step: f32,
}

impl ConstructionSiteSpawnData {
    /// Validates the provided arguments and returns a new instance of [ConstructionSiteSpawnData].
    /// The current progress should only be above 0 when loading save games.
    pub fn new(
        build_order: Vec<ConstructableModuleId>,
        current_progress: f32,
        modules: &ConstructableModules,
        item_manifest: &ItemManifest,
    ) -> Self {
        let next_construction_step = build_order
            .first()
            .and_then(|x| modules.get(x))
            .map_or(0, |x| x.next_step_at_progress(current_progress));

        Self::at_construction_step(
            PersistentConstructionSiteId::next(),
            build_order,
            current_progress,
            next_construction_step,
            modules,
            item_manifest,
        )
    }

    /// Same as [Self::new] for construction sites which have already consumed the materials for some steps.
    pub fn at_construction_step(
        id: PersistentConstructionSiteId,
        build_order: Vec<ConstructableModuleId>,
        current_progress: f32,
        next_construction_step: usize,
        modules: &ConstructableModules,
        item_manifest: &ItemManifest,
    ) -> Self {
        debug_assert!(
            build_order.is_empty().not(),
            "New ConstructionSite build_order should never be empty!"
        );

        let progress_until_next_step = build_order
            .first()
            .and_then(|x| modules.get(x))
            .map_or(0.0, |x| {
                x.progress_required_for_step(next_construction_step)
            });

        let buys = create_buy_orders_for_remaining_materials(
            &build_order,
            next_construction_step,
            modules,
            item_manifest,
        );

        Self {
            id,
            build_order,
            current_progress,
            buys,
            next_construction_step,
            progress_until_next_step,
        }
    }
}

/// Creates orders for everything that's still required to finish the provided modules.
pub fn create_buy_orders_for_remaining_materials(
    build_order: &[ConstructableModuleId],
    next_construction_step: usize,
    modules: &ConstructableModules,
    item_manifest: &ItemManifest,
) -> BuyOrders {
    let mut remaining_materials = HashMap::<ItemId, u32>::new();
    for (index, module) in build_order.iter().enumerate() {
        let Some(module) = modules.get(module) else {
            error!("Unable to find module data for {module:?}!");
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
                let price = item_manifest[id].price.max;
                (
                    id,
                    BuyOrderData {
                        amount,
                        price,
                        buy_up_to: amount,
                        price_setting: PriceSetting::Fixed(price),
                    },
                )
            })
            .collect(),
    }
}

// TODO: Unit spawning should happen through events, piping all that data through is annoying...

/// Creates a new Station Entity with all the required bells and whistles attached.
/// Unless we are loading a save file, new stations should always spawn with a construction site and no modules built or.
#[allow(clippy::too_many_arguments)] // It's hopeless... :')
pub fn spawn_station(
    commands: &mut Commands,
    sector_query: &mut Query<(&mut Sector, Option<&SectorWithCelestials>)>,
    station_id_map: &mut StationIdMap,
    construction_site_id_map: &mut ConstructionSiteIdMap,
    sprites: &SpriteHandles,
    stock_planner: &StockPlanner,
    modules: &ConstructableModules,
    data: StationSpawnData,
) -> StationEntity {
    let (mut sector, sector_with_celestials) = sector_query
        .get_mut(data.sector_position.sector.into())
        .unwrap();

    let has_manual_trades = data.manual_trades.is_some();
    let stock_plan = data.manual_trades.unwrap_or_else(|| {
        stock_planner.create_plan(data.production.as_ref(), data.shipyard.as_ref(), &[])
    });

    // TODO: Station Icon should be part of spawn data
    let final_plan = stock_planner.create_plan(
        data.production.as_ref(),
        data.shipyard.as_ref(),
        data.construction_site
            .as_ref()
            .map_or(&[], |x| &x.build_order),
    );
    let sold_item = stock_plan
        .items()
        .chain(final_plan.items())
        .find(|(_, usage)| matches!(usage, StockUsage::Sell | StockUsage::SellSurplus));
    let icon_sprite = match sold_item {
        None => {
            if data.shipyard.is_some() {
                sprites.icon_ship.clone()
            } else {
                sprites.icon_unknown.clone()
            }
        }
        Some((item, _)) => stock_planner.items[item].icon.clone(),
    };

    let simulation_transform = SimulationTransform::from_translation(
        data.sector_position.local_position + sector.world_pos,
    );

    // TODO: Icon EntityID needs to be persisted since we want to be able to change it
    let icon_entity = commands
        .spawn((
            Name::new(format!("{} (Icon)", data.name)),
            Sprite::from_image(icon_sprite),
            Transform::from_translation(Vec3::new(0.0, 0.0, 0.1)),
        ))
        .id();

    let entity = commands
        .spawn((
            Name::new(data.name.clone()),
            SelectableEntity::Station,
            Sprite::from_image(sprites.station.clone()),
            simulation_transform.as_bevy_transform(constants::z_layers::STATION),
            simulation_transform,
            SimulationScale::default(),
            Owner {
                faction_id: data.owner,
            },
        ))
        .id();

    sector.add_station(commands, data.sector_position.sector, entity.into());

    let construction_site = data.construction_site.map(|construction_site| {
        spawn_construction_site(
            commands,
            construction_site_id_map,
            &mut sector,
            sprites,
            &data.name,
            data.sector_position,
            entity.into(),
            sector_with_celestials.map(|x| &x.center_mass),
            construction_site,
        )
    });

    let mut entity_commands = commands.entity(entity);
    entity_commands.add_child(icon_entity);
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

    if let Some(center_mass) = sector_with_celestials {
        let polar_coordinates =
            PolarCoordinates::from_cartesian(&data.sector_position.local_position);
        entity_commands.insert(ConstantOrbit::new(
            polar_coordinates,
            &center_mass.center_mass,
        ));
    }

    entity_commands.insert((inventory, data.extensions));
    station_id_map.insert(data.id, entity.into());
    entity.into()
}

/// Spawns a construction site for the specified station entity.
/// This can happen in two situations:
///
/// a) A new station was just spawned. A construction site will be automatically attached to it.
///
/// b) An existing station is supposed to be expanded with additional modules.
#[allow(clippy::too_many_arguments)] // It's hopeless... :')
pub fn spawn_construction_site(
    commands: &mut Commands,
    construction_site_id_map: &mut ConstructionSiteIdMap,
    sector: &mut Sector,
    sprites: &SpriteHandles,
    station_name: &str,
    sector_position: SectorPosition,
    station_entity: StationEntity,
    center_mass: Option<&CelestialMass>,
    data: ConstructionSiteSpawnData,
) -> ConstructionSiteEntity {
    let simulation_transform =
        SimulationTransform::from_translation(sector_position.local_position + sector.world_pos);

    let construction_site = ConstructionSite {
        id: data.id,
        station: station_entity,
        build_order: data.build_order,
        current_build_progress: data.current_progress,
        total_build_power_of_ships: 0,
        construction_ships: Default::default(),
        status: ConstructionSiteStatus::MissingBuilders,
        next_construction_step: data.next_construction_step,
        progress_until_next_step: data.progress_until_next_step,
    };

    let entity = commands
        .spawn((
            Name::new(station_name.to_string() + " (Construction Site)"),
            construction_site,
            simulation_transform.as_bevy_transform(constants::z_layers::BUILD_SITE),
            SimulationTransform::new(
                simulation_transform.translation,
                simulation_transform.rotation,
            ),
            SimulationScale::default(),
            Sprite {
                image: sprites.construction_site.clone(),
                ..Default::default()
            },
            Anchor(Vec2::splat(-0.7)),
            Inventory::new(u32::MAX),
            data.buys,
            // TODO: We don't really want to "dock" at construction sites, so this is not truly necessary
            DockingBay::new(
                constants::CONSTRUCTION_SITE_SHIP_CAPACITY,
                constants::SIMULTANEOUS_CONSTRUCTION_SITE_INTERACTIONS,
            ),
        ))
        .id();

    if let Some(center_mass) = center_mass {
        let polar_coordinates = PolarCoordinates::from_cartesian(&sector_position.local_position);
        commands
            .entity(entity)
            .insert(ConstantOrbit::new(polar_coordinates, center_mass));
    }

    let entity = ConstructionSiteEntity::from(entity);
    construction_site_id_map.insert(data.id, entity);
    sector.add_construction_site(commands, sector_position.sector, entity);
    entity
}
