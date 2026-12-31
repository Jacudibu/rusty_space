//! What happens on a planet after the first spaceport is there.

mod helpers;

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::{App, Entity, Vec2};
use common::commands::TaskInsertionMode;
use common::components::production_facility::ProductionFacility;
use common::components::ship_behavior::ShipBehavior;
use common::components::{
    ConstructionSite, DockingBay, IsDocked, OnPlanet, Ship, Station, StationExtensions, Workforce,
};
use common::constants::TICKS_PER_SECOND;
use common::energy_demand::EnergyDemand;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_wrappers::ConstructionSiteEntity;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::ship_behaviors::AutoConstructBehavior;
use common::types::ship_tasks::{ExchangeWares, TransferItems};
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID, ItemId, PlanetBuildingId,
    ProducerId, RecipeId, SPACEPORT_ID,
};
use helpers::*;
use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand, RequestedTask};
use rstest::rstest;
use universe_builder::celestial_builder::SectorCelestialBuilder;

const MINE: PlanetBuildingId = PlanetBuildingId::from_name("iron_ore_mine");
const STORAGE: PlanetBuildingId = PlanetBuildingId::from_name("storage");
const SOLAR: PlanetBuildingId = PlanetBuildingId::from_name("solar_power_plant");
const STEEL_BEAM: ItemId = ItemId::from_name("steel_beam_item");
const PANEL: ItemId = ItemId::from_name("panel_item");
const COMPOSITE: ItemId = ItemId::from_name("composite_item");

/// Just like around the sun.
const HOT: f32 = 130.0;
const TEMPERATE: f32 = 240.0;
const COLD: f32 = 390.0;

struct TestUniverse {
    app: App,
    faction: PersistentFactionId,
    colony: Entity,
}

impl TestUniverse {
    /// There's a colony with a spaceport and a couple of other buildings.
    fn new(distance: f32, buildings: &[(PlanetBuildingId, &str)]) -> Self {
        let mut universe = create_test_app();
        let faction = PersistentFactionId::next();
        let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO);
        let ores = vec![IRON_ORE_ITEM_ID];
        let planet = CelestialKindSaveData::Terrestrial { ores };
        let planet = SectorCelestialBuilder::new(planet, Vec2::new(0.0, distance));
        let planet_id = planet.id;
        let sun = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
        universe
            .sectors
            .add(LEFT_SECTOR)
            .with_owner(faction)
            // Nobody delivers any new ones
            .with_energy_cells(1_000)
            .with_celestial(star.with_mass(sun))
            .with_celestial(planet);
        let colony = universe
            .stations
            .add(left(0.0, distance), "Colony", faction)
            .with_colony(planet_id);
        for (building, recipe) in buildings {
            colony.with_production(1, *building, RecipeId::from_name(recipe));
        }
        colony.inventory = Some(Default::default());

        let behavior = ShipBehaviorSaveData::AutoConstruct;
        let position = left(0.0, 100.0);
        universe.add_ship(
            MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
            position.clone(),
            "Builder",
            behavior,
        );

        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            position,
            0.0,
            "Transporter",
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );

        let mut app = universe.build();
        let colony = single::<OnPlanet>(&mut app);
        Self {
            app,
            faction,
            colony,
        }
    }

    fn set_amount(&mut self, building: PlanetBuildingId, amount: u32) {
        let station = get::<Station>(&self.app, self.colony).id;
        let building = ConstructableModuleId::PlanetBuilding(building);
        self.app.world_mut().write_message(IssuedPlayerCommand {
            faction: self.faction,
            command: PlayerCommand::ChangeModules {
                station,
                changes: ModuleChanges {
                    amounts: [(building, amount)].into(),
                    build_order: Vec::new(),
                    cancelled: Default::default(),
                },
            },
        });
        run_ticks(&mut self.app, 1);
    }

    fn site(&self) -> Option<Entity> {
        let station = get::<Station>(&self.app, self.colony);
        station.construction_site.map(|x| x.into())
    }

    fn required(&self, item: ItemId) -> u32 {
        let orders = get::<BuyOrders>(&self.app, self.site().unwrap()).orders();
        orders.get(&item).map_or(0, |x| x.amount)
    }

    fn deliver_everything(&mut self) {
        let site = self.site().unwrap();
        let orders = get::<BuyOrders>(&self.app, site).orders().iter();
        let missing: Vec<_> = orders.map(|(item, x)| (*item, x.amount)).collect();
        for (item, amount) in missing {
            give(&mut self.app, site, item, amount);
        }
    }

    fn wait_for_construction(&mut self) {
        let colony = self.colony;
        run_until(&mut self.app, 2000, "the construction to finish", |app| {
            get::<Station>(app, colony).construction_site.is_none()
        });
        run_ticks(&mut self.app, 1);
    }

    fn stored(&self, item: ItemId) -> u32 {
        stored(&self.app, self.colony, item)
    }
}

#[test]
fn colonies_construct_buildings_on_their_own() {
    let mut universe = TestUniverse::new(TEMPERATE, &[]);
    universe.set_amount(MINE, 2);

    // The spaceport already makes them more expensive, and the first mine does that for the second one
    assert_eq!(44 + 48, universe.required(STEEL_BEAM));
    assert_eq!(22 + 24, universe.required(PANEL));

    // Builders don't even try to help
    run_ticks(&mut universe.app, 50);
    let builder = find_by_name(&mut universe.app, "Builder");
    assert!(
        universe
            .app
            .world()
            .get::<ShipBehavior<AutoConstructBehavior>>(builder)
            .is_some()
    );
    assert!(is_idle(&universe.app, builder));
    let site = get::<ConstructionSite>(&universe.app, universe.site().unwrap());
    assert_eq!(0.0, site.current_build_progress());

    universe.deliver_everything();
    universe.wait_for_construction();
    let production = get::<ProductionFacility>(&universe.app, universe.colony);
    assert_eq!(2, production.modules[&ProducerId::Building(MINE)].amount);
    assert!(is_idle(&universe.app, builder));

    // The next one takes that into account
    universe.set_amount(STORAGE, 1);
    assert_eq!(52, universe.required(STEEL_BEAM));
}

/// That's only necessary once there's a spaceport, see `the_first_spaceport_is_supplied_from_orbit`.
#[test]
fn ships_have_to_land_in_order_to_deliver_materials() {
    let mut universe = TestUniverse::new(TEMPERATE, &[]);
    universe.set_amount(STORAGE, 1);
    let site = universe.site().unwrap();
    let app = &mut universe.app;
    let ship = find_by_name(app, "Transporter");
    give(app, ship, STEEL_BEAM, 5);

    // It's not enough to be close to the planet
    let data = ExchangeWareData::Sell(STEEL_BEAM, 5);
    let from_orbit = TransferItems::new(ConstructionSiteEntity::from(site).into(), data);
    command(app, ship, from_orbit, TaskInsertionMode::Append);
    run_ticks(app, 1);
    assert!(is_idle(app, ship));

    let issued_command = IssuedPlayerCommand {
        faction: universe.faction,
        command: PlayerCommand::GiveTask {
            ships: vec![get::<Ship>(app, ship).id()],
            task: RequestedTask::ExchangeWares {
                target: get::<ConstructionSite>(app, site).id.into(),
                data,
            },
            insertion_mode: TaskInsertionMode::Append,
        },
    };
    app.world_mut().write_message(issued_command);
    run_until(app, 2000, "the materials to be delivered", |app| {
        stored(app, site, STEEL_BEAM) == 5
    });
    assert_eq!(universe.colony, Entity::from(get::<IsDocked>(app, ship).at));
    assert_eq!(0, stored(app, ship, STEEL_BEAM));
    assert_eq!(0, total_planned(app, STEEL_BEAM));
}

/// The construction site is gone by then, but that's no reason to leave.
#[test]
fn landed_ships_keep_their_cargo_if_the_building_is_already_finished() {
    let mut universe = TestUniverse::new(TEMPERATE, &[]);
    universe.set_amount(STORAGE, 1);
    let site = ConstructionSiteEntity::from(universe.site().unwrap());
    let ship = find_by_name(&mut universe.app, "Transporter");
    give(&mut universe.app, ship, STEEL_BEAM, 5);
    let task = ExchangeWares::new(site.into(), ExchangeWareData::Sell(STEEL_BEAM, 5));
    command(&mut universe.app, ship, task, TaskInsertionMode::Append);
    run_until(&mut universe.app, 2000, "the ship to land", |app| {
        app.world().get::<IsDocked>(ship).is_some()
    });

    universe
        .app
        .world_mut()
        .entity_mut(Entity::from(site))
        .despawn();
    run_ticks(&mut universe.app, 3);
    assert!(is_idle(&universe.app, ship));
    assert!(universe.app.world().get::<IsDocked>(ship).is_some());
    assert_eq!(5, stored(&universe.app, ship, STEEL_BEAM));
    assert_eq!(0, total_planned(&mut universe.app, STEEL_BEAM));
}

#[test]
fn materials_from_the_storage_are_used_first() {
    let mut universe = TestUniverse::new(TEMPERATE, &[]);
    let capacity = get::<Inventory>(&universe.app, universe.colony).capacity();
    give(&mut universe.app, universe.colony, STEEL_BEAM, 50);
    universe.set_amount(STORAGE, 1);
    let site = universe.site().unwrap();
    give(&mut universe.app, site, PANEL, 22);
    universe.wait_for_construction();

    assert_eq!(50 - 44, universe.stored(STEEL_BEAM));
    let new_capacity = get::<Inventory>(&universe.app, universe.colony).capacity();
    assert_eq!(capacity + 50_000, new_capacity);
}

#[test]
fn some_planets_need_additional_materials() {
    let mut universe = TestUniverse::new(COLD, &[]);
    universe.set_amount(STORAGE, 1);
    assert_eq!(44, universe.required(STEEL_BEAM));
    assert_eq!(11, universe.required(COMPOSITE));
}

#[test]
fn everything_gets_cheaper_once_something_is_torn_down() {
    let mine = (MINE, "iron_ore_recipe_mine");
    let mut universe = TestUniverse::new(TEMPERATE, &[mine]);
    universe.set_amount(STORAGE, 1);
    assert_eq!(48, universe.required(STEEL_BEAM));

    universe.set_amount(MINE, 0);
    run_ticks(&mut universe.app, 1);
    assert_eq!(44, universe.required(STEEL_BEAM));
    assert!(
        universe
            .app
            .world()
            .get::<ProductionFacility>(universe.colony)
            .is_none()
    );

    universe.deliver_everything();
    universe.wait_for_construction();
    let capacity = get::<Inventory>(&universe.app, universe.colony).capacity();
    universe.set_amount(STORAGE, 0);
    run_ticks(&mut universe.app, 1);
    let extensions = get::<StationExtensions>(&universe.app, universe.colony);
    assert_eq!(1, extensions.buildings.len());
    assert!(extensions.buildings.contains_key(&SPACEPORT_ID));
    let new_capacity = get::<Inventory>(&universe.app, universe.colony).capacity();
    assert_eq!(capacity - 50_000, new_capacity);
    assert!(get::<DockingBay>(&universe.app, universe.colony).capacity > 0);
}

#[test]
fn mines_only_need_energy_cells() {
    let mine = (MINE, "iron_ore_recipe_mine");
    let mut universe = TestUniverse::new(TEMPERATE, &[mine]);
    let colony = universe.colony;
    let buys = get::<BuyOrders>(&universe.app, colony).orders();
    assert!(buys.contains_key(&ENERGY_CELL_ITEM_ID));
    let sells = get::<SellOrders>(&universe.app, colony).orders();
    assert!(sells.contains_key(&IRON_ORE_ITEM_ID));

    run_ticks(&mut universe.app, 30 * TICKS_PER_SECOND as usize);
    assert_eq!(0, universe.stored(IRON_ORE_ITEM_ID));

    give(&mut universe.app, colony, ENERGY_CELL_ITEM_ID, 2);
    let event = InventoryForProductionChangedEvent::new(colony);
    universe.app.world_mut().write_message(event);
    run_until(&mut universe.app, 250, "the first ore", |app| {
        stored(app, colony, IRON_ORE_ITEM_ID) == 10
    });
    assert_eq!(0, universe.stored(ENERGY_CELL_ITEM_ID));
}

/// It's 163 % with 130 units between the planet and the sun, and 51 % with 390.
#[rstest]
#[case::hot(HOT, 9_200)]
#[case::temperate(TEMPERATE, 15_000)]
#[case::cold(COLD, 29_400)]
fn solar_power_depends_on_the_sunlight(#[case] distance: f32, #[case] duration: usize) {
    let solar = (SOLAR, "energy_cells_recipe_solar_power_plant");
    let mut universe = TestUniverse::new(distance, &[solar]);
    let ticks = duration * TICKS_PER_SECOND as usize / 1000;
    run_ticks(&mut universe.app, ticks - 5);
    assert_eq!(0, universe.stored(ENERGY_CELL_ITEM_ID));
    run_ticks(&mut universe.app, 10);
    assert_eq!(15, universe.stored(ENERGY_CELL_ITEM_ID));
}

#[test]
fn workers_want_the_same_as_on_stations() {
    let mine = (MINE, "iron_ore_recipe_mine");
    let universe = TestUniverse::new(TEMPERATE, &[mine]);
    let buys = get::<BuyOrders>(&universe.app, universe.colony).orders();
    for item in ["meal_item", "tool_item", "gadget_item"] {
        assert!(buys.contains_key(&ItemId::from_name(item)), "{item}");
    }
    let workforce = get::<Workforce>(&universe.app, universe.colony);
    assert_eq!(0, workforce.happiness);
}

#[test]
fn generators_do_not_care_about_buildings() {
    let mine = (MINE, "iron_ore_recipe_mine");
    let mut universe = TestUniverse::new(TEMPERATE, &[mine]);
    let sector = find_sector(&mut universe.app, LEFT_SECTOR).into();
    let modules = move |demand: EnergyDemand| demand.modules_in(sector);
    assert_eq!(
        0,
        universe.app.world_mut().run_system_once(modules).unwrap()
    );
}

/// It's not a product just because some of it is made here.
#[test]
fn missing_ingredients_are_bought_even_if_some_are_made_here() {
    let solar = (SOLAR, "energy_cells_recipe_solar_power_plant");
    let electrolyzer = PlanetBuildingId::from_name("electrolyzer");
    let recipe = "hydrogen_recipe_electrolyzer";
    let mut universe = TestUniverse::new(TEMPERATE, &[solar, (electrolyzer, recipe)]);
    let orders = |universe: &TestUniverse| {
        let buys = get::<BuyOrders>(&universe.app, universe.colony).orders();
        let sells = get::<SellOrders>(&universe.app, universe.colony).orders();
        (
            buys.contains_key(&ENERGY_CELL_ITEM_ID),
            sells.contains_key(&ENERGY_CELL_ITEM_ID),
        )
    };
    universe.set_amount(electrolyzer, 2);
    universe.deliver_everything();
    universe.wait_for_construction();
    assert_eq!((true, false), orders(&universe));
}
