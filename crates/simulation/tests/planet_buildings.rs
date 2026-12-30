//! What happens on a planet after the first spaceport is there.

mod helpers;

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::{App, Entity, Vec2};
use common::components::production_facility::ProductionFacility;
use common::components::ship_behavior::ShipBehavior;
use common::components::{
    ConstructionSite, DockingBay, OnPlanet, Station, StationExtensions, Workforce,
};
use common::constants::TICKS_PER_SECOND;
use common::energy_demand::EnergyDemand;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_behaviors::AutoConstructBehavior;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID, ItemId, PlanetBuildingId,
    ProducerId, RecipeId, SPACEPORT_ID,
};
use helpers::*;
use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand};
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
            position,
            "Builder",
            behavior,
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
        run_until(&mut self.app, 2500, "the construction to finish", |app| {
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
    assert_eq!(0.0, site.current_build_progress);

    universe.deliver_everything();
    universe.wait_for_construction();
    let production = get::<ProductionFacility>(&universe.app, universe.colony);
    assert_eq!(2, production.modules[&ProducerId::Building(MINE)].amount);
    assert!(is_idle(&universe.app, builder));

    // The next one takes that into account
    universe.set_amount(STORAGE, 1);
    assert_eq!(52, universe.required(STEEL_BEAM));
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
    let production = get::<ProductionFacility>(&universe.app, universe.colony);
    let left: Vec<_> = production.modules.keys().collect();
    assert_eq!(vec![&ProducerId::Building(SPACEPORT_ID)], left);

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
    // A single mine doesn't need more than what the spaceport makes on its own
    assert!(!buys.contains_key(&ENERGY_CELL_ITEM_ID));
    let sells = get::<SellOrders>(&universe.app, colony).orders();
    assert!(sells.contains_key(&IRON_ORE_ITEM_ID));

    // The spaceport makes some energy cells, but only for launches
    run_ticks(&mut universe.app, 65 * TICKS_PER_SECOND as usize);
    assert_eq!(15, universe.stored(ENERGY_CELL_ITEM_ID));
    assert_eq!(0, universe.stored(IRON_ORE_ITEM_ID));

    give(&mut universe.app, colony, ENERGY_CELL_ITEM_ID, 37);
    let event = InventoryForProductionChangedEvent::new(colony);
    universe.app.world_mut().write_message(event);
    run_ticks(&mut universe.app, 1);
    assert_eq!(50, universe.stored(ENERGY_CELL_ITEM_ID));
    run_until(&mut universe.app, 250, "the first ore", |app| {
        stored(app, colony, IRON_ORE_ITEM_ID) == 10
    });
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
    // The spaceport makes some of them as well
    let from_spaceport = ticks as u32 / 200 * 5;
    run_ticks(&mut universe.app, ticks - 5);
    assert_eq!(from_spaceport, universe.stored(ENERGY_CELL_ITEM_ID));
    run_ticks(&mut universe.app, 10);
    assert_eq!(from_spaceport + 15, universe.stored(ENERGY_CELL_ITEM_ID));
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

#[test]
fn spaceports_only_sell_what_they_do_not_need_for_launches() {
    let mut universe = TestUniverse::new(TEMPERATE, &[]);
    let colony = universe.colony;
    let for_sale = |universe: &TestUniverse| {
        let orders = get::<SellOrders>(&universe.app, colony).orders();
        orders[&ENERGY_CELL_ITEM_ID].amount
    };
    give(&mut universe.app, colony, ENERGY_CELL_ITEM_ID, 50);
    run_ticks(&mut universe.app, 35 * TICKS_PER_SECOND as usize);
    assert_eq!(55, universe.stored(ENERGY_CELL_ITEM_ID));
    assert_eq!(5, for_sale(&universe));

    // Every one of them has its own reserve
    universe.set_amount(SPACEPORT_ID, 2);
    universe.deliver_everything();
    universe.wait_for_construction();
    let production = get::<ProductionFacility>(&universe.app, colony);
    let spaceports = &production.modules[&ProducerId::Building(SPACEPORT_ID)];
    assert_eq!(2, spaceports.amount);
    let element = |universe: &TestUniverse| {
        let inventory = get::<Inventory>(&universe.app, colony);
        inventory.get(&ENERGY_CELL_ITEM_ID).unwrap().reserve
    };
    assert_eq!(100, element(&universe));

    universe.set_amount(SPACEPORT_ID, 1);
    run_ticks(&mut universe.app, 1);
    assert_eq!(50, element(&universe));
}
