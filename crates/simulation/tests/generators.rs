//! Generators determine who owns a sector, for as long as somebody delivers energy cells to them.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::TaskInsertionMode;
use common::components::production_facility::ProductionFacility;
use common::components::ship_behavior::ShipBehavior;
use common::components::shipyard::Shipyard;
use common::components::{ConstructionSite, ConstructionSiteStatus, Generator, Owner, Sunlight};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::simulation_time::SimulationTimestamp;
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_id_map::GeneratorIdMap;
use common::types::entity_wrappers::GeneratorEntity;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_behaviors::AutoTradeBehavior;
use common::types::ship_tasks::TransferItems;
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};
use economy::{BuyOrders, ExchangeWareData, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY_CELLS, IRON_ORE_ITEM_ID as IRON,
    ItemManifest, REFINED_METALS_ITEM_ID as METALS, REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID,
    SOLAR_PANELS_MODULE_T0_ID, STORAGE_MODULE_T0_ID, WAFER_ITEM_ID as WAFERS,
};
use helpers::*;
use hexx::Hex;
use persistence::data::{CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use rstest::rstest;
use test_utils::test_app::TestApp;
use universe_builder::celestial_builder::SectorCelestialBuilder;

/// Generators store enough energy cells for ten minutes.
const TEN_MINUTES: usize = 10 * 60 * 10;

/// How many energy cells our ships have on board.
const CARGO: u32 = 20;

/// A universe with a generator on the left, a forge which works for as long as it has power, and one transporter for each
/// of two factions. Both of them have energy cells on board, but nobody tells them to deliver those to anyone.
struct TestUniverse {
    app: App,
    us: PersistentFactionId,
    them: PersistentFactionId,
}

impl TestUniverse {
    /// The generator has this many energy cells and belongs to us. It's dormant if there aren't any.
    fn new(energy_cells: u32) -> Self {
        Self::new_with(energy_cells, |_, _| {})
    }

    fn new_with(
        energy_cells: u32,
        add_more: impl FnOnce(&mut TestApp, PersistentFactionId),
    ) -> Self {
        let [us, them] = [PersistentFactionId::next(), PersistentFactionId::next()];
        let mut universe = create_test_app();
        let sector = universe.sectors.add(LEFT_SECTOR);
        if energy_cells > 0 {
            sector.with_owner(us).with_energy_cells(energy_cells);
        }
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));
        universe
            .stations
            .add(left(0.0, 150.0), "Forge", us)
            .with_basic_modules()
            .with_production(
                1,
                REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                REFINED_METALS_RECIPE_T0_ID,
            )
            .inventory = Some(InventorySaveData {
            items: vec![(IRON, 200)],
        });
        for (name, y, faction) in [("Our Ship", 50.0, us), ("Their Ship", -50.0, them)] {
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(50.0, y),
                0.0,
                name,
                ShipBehaviorSaveData::HoldPosition,
                faction,
            );
        }
        add_more(&mut universe, us);

        let mut app = universe.build();
        for name in ["Our Ship", "Their Ship"] {
            let ship = find_by_name(&mut app, name);
            give(&mut app, ship, ENERGY_CELLS, CARGO);
        }
        Self { app, us, them }
    }

    fn run(&mut self, ticks: usize) {
        run_ticks(&mut self.app, ticks);
    }

    fn find(&mut self, name: &str) -> Entity {
        find_by_name(&mut self.app, name)
    }

    fn generator(&self, sector: Hex) -> Entity {
        let ids = self.app.world().resource::<GeneratorIdMap>();
        (*ids.get_entity(&sector).unwrap()).into()
    }

    fn energy_cells(&self) -> u32 {
        stored(&self.app, self.generator(LEFT_SECTOR), ENERGY_CELLS)
    }

    /// Sectors and their generators always belong to the same faction.
    fn owner_of(&mut self, sector: Hex) -> Option<PersistentFactionId> {
        let generator = self.generator(sector);
        let sector = find_sector(&mut self.app, sector);
        let [sector, generator] =
            [sector, generator].map(|x| self.app.world().get::<Owner>(x).map(|x| x.faction_id));
        assert_eq!(sector, generator);
        sector
    }

    fn owner(&mut self) -> Option<PersistentFactionId> {
        self.owner_of(LEFT_SECTOR)
    }

    fn owner_of_station(&mut self, name: &str) -> PersistentFactionId {
        let station = self.find(name);
        get::<Owner>(&self.app, station).faction_id
    }

    fn suppliers(&self) -> Vec<PersistentFactionId> {
        let generator = get::<Generator>(&self.app, self.generator(LEFT_SECTOR));
        generator.suppliers.iter().copied().collect()
    }

    fn send(&mut self, faction: PersistentFactionId, command: PlayerCommand) {
        let command = IssuedPlayerCommand { faction, command };
        self.app.world_mut().write_message(command);
    }

    fn supply(&mut self, faction: PersistentFactionId, sector: Hex, is_enabled: bool) {
        self.send(
            faction,
            PlayerCommand::SupplyGenerator { sector, is_enabled },
        );
        self.run(1);
    }

    /// Tells a ship to unload its energy cells at the generator.
    fn deliver(&mut self, ship: &str) {
        let ship = self.find(ship);
        let generator = GeneratorEntity::from(self.generator(LEFT_SECTOR));
        let data = ExchangeWareData::Sell(ENERGY_CELLS, CARGO);
        let task = TransferItems::new(generator.into(), data);
        command(&mut self.app, ship, task, TaskInsertionMode::Append);
        self.run(1);
        assert!(!is_idle(&self.app, ship));
    }

    fn deliver_and_wait(&mut self, ship: &str) {
        self.deliver(ship);
        let ship = self.find(ship);
        run_until(&mut self.app, 1000, "the delivery", |app| {
            stored(app, ship, ENERGY_CELLS) == 0
        });
    }

    fn trade(&mut self, ship: &str) {
        let ship = self.find(ship);
        let behavior = ShipBehavior::new(AutoTradeBehavior {}, SimulationTimestamp::MIN);
        self.app.world_mut().entity_mut(ship).insert(behavior);
    }

    fn is_producing(&mut self, station: &str) -> bool {
        let station = self.find(station);
        let production = get::<ProductionFacility>(&self.app, station);
        production
            .modules
            .values()
            .any(|x| !x.running_recipes.is_empty())
    }
}

#[rstest]
// 10 for the sector, 5 modules
#[case::a_single_station(0, 20)]
#[case::another_one_with_two_modules(2, 24)]
fn every_module_uses_up_more_energy_cells(
    #[case] additional_modules: u32,
    #[case] expected_per_minute: u32,
) {
    let mut universe = TestUniverse::new_with(1000, |universe, faction| {
        if additional_modules > 0 {
            universe
                .stations
                .add(left(0.0, -150.0), "Storage", faction)
                .with_storage(additional_modules, STORAGE_MODULE_T0_ID);
        }
    });
    universe.run(1);
    let before = universe.energy_cells();
    universe.run(3 * 60 * 10);
    assert_eq!(3 * expected_per_minute, before - universe.energy_cells());

    // Full generators always last equally long
    let generator = universe.generator(LEFT_SECTOR);
    let buy_orders = get::<BuyOrders>(&universe.app, generator).orders();
    assert_eq!(1, buy_orders.len());
    let storage = buy_orders[&ENERGY_CELLS].buy_up_to;
    assert_eq!(10 * expected_per_minute, storage);
}

#[test]
fn new_modules_make_generators_store_more() {
    let mut universe = TestUniverse::new_with(1000, |universe, faction| {
        universe
            .stations
            .add(left(150.0, 0.0), "Construction Site", faction)
            .with_construction_site(vec![ConstructableModuleId::StorageModule(
                STORAGE_MODULE_T0_ID,
            )]);
        universe.ships.add(
            MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
            left(100.0, 0.0),
            0.0,
            "Builder",
            ShipBehaviorSaveData::AutoConstruct,
            faction,
        );
    });
    let generator = universe.generator(LEFT_SECTOR);
    let storage = |app: &App| get::<BuyOrders>(app, generator).orders()[&ENERGY_CELLS].buy_up_to;
    assert_eq!(200, storage(&universe.app));

    let site = single::<ConstructionSite>(&mut universe.app);
    give(&mut universe.app, site, IRON, 100);
    run_until(&mut universe.app, 5000, "the module", |app| {
        count::<IsConstructionSite>(app) == 0
    });
    universe.run(1);
    assert_eq!(220, storage(&universe.app));
}

#[test]
fn sectors_become_neutral_as_soon_as_their_generator_runs_dry() {
    // That's exactly as much as it's able to store
    let mut universe = TestUniverse::new(200);
    universe.run(TEN_MINUTES - 10);
    assert_eq!(Some(universe.us), universe.owner());
    assert!(universe.is_producing("Forge"));

    universe.run(20);
    assert_eq!(None, universe.owner());
    assert_eq!(0, universe.energy_cells());
    // Nobody else powers the generator, so it might still come back to us
    let us = universe.us;
    assert_eq!(us, universe.owner_of_station("Forge"));
    assert_eq!(vec![universe.us], universe.suppliers());
}

#[test]
fn stations_without_power_finish_what_they_have_started() {
    let mut universe = TestUniverse::new(1);
    universe.run(1);
    assert!(universe.is_producing("Forge"));
    let forge = universe.find("Forge");
    let metals_before = stored(&universe.app, forge, METALS);

    universe.run(1000);
    assert_eq!(None, universe.owner());
    assert!(!universe.is_producing("Forge"));
    assert_eq!(metals_before + 13, stored(&universe.app, forge, METALS));
    assert!(stored(&universe.app, forge, IRON) > 0);

    // It continues right away once there's power again
    universe.deliver_and_wait("Our Ship");
    universe.run(1);
    assert_eq!(Some(universe.us), universe.owner());
    assert!(universe.is_producing("Forge"));
}

#[test]
fn whoever_powers_a_dormant_generator_claims_the_sector() {
    let mut universe = TestUniverse::new_with(0, |universe, us| {
        universe
            .stations
            .add(left(-150.0, 0.0), "Shipyard", us)
            .with_basic_modules()
            .with_shipyard(1, SHIPYARD_MODULE_T0_ID);
        // It's not in the same sector
        universe
            .stations
            .add(right(0.0, 150.0), "Outpost", us)
            .with_basic_modules();
    });
    universe.run(100);
    assert_eq!(None, universe.owner());
    assert!(!universe.is_producing("Forge"));

    universe.deliver_and_wait("Their Ship");
    universe.run(1);
    let (us, them) = (universe.us, universe.them);
    assert_eq!(Some(them), universe.owner());
    assert_eq!(None, universe.owner_of(RIGHT_SECTOR));
    assert_eq!(vec![them], universe.suppliers());
    for station in ["Forge", "Shipyard"] {
        assert_eq!(them, universe.owner_of_station(station));
    }
    assert_eq!(us, universe.owner_of_station("Outpost"));
    assert!(universe.is_producing("Forge"));
    // The first one is already being used up
    assert_eq!(CARGO - 1, universe.energy_cells());
}

/// The new owner doesn't have access to the templates of the previous one.
#[test]
fn ship_orders_do_not_survive_a_new_owner() {
    let mut universe = TestUniverse::new_with(0, |universe, us| {
        universe
            .stations
            .add(left(-150.0, 0.0), "Shipyard", us)
            .with_basic_modules()
            .with_shipyard(1, SHIPYARD_MODULE_T0_ID)
            .with_ship_order(MOCK_TRANSPORT_SHIP_CONFIG_ID.id, 3)
            .inventory = Some(InventorySaveData {
            items: vec![(METALS, 100), (WAFERS, 100)],
        });
    });
    let shipyard = universe.find("Shipyard");
    let queue = |app: &App| get::<Shipyard>(app, shipyard).queue.len();
    let is_building = |app: &App| {
        let modules = &get::<Shipyard>(app, shipyard).modules;
        modules.values().any(|x| !x.active.is_empty())
    };
    universe.run(100);
    assert_eq!(1, queue(&universe.app));
    assert!(!is_building(&universe.app));

    universe.deliver_and_wait("Their Ship");
    universe.run(1);
    assert_eq!(0, queue(&universe.app));
    assert!(!is_building(&universe.app));
}

#[test]
fn only_the_first_delivery_claims_the_sector() {
    let mut universe = TestUniverse::new(0);
    universe.deliver("Our Ship");
    universe.deliver_and_wait("Their Ship");
    universe.run(100);
    let [ours, theirs] = ["Our Ship", "Their Ship"].map(|x| universe.find(x));
    let cargo = [ours, theirs].map(|x| stored(&universe.app, x, ENERGY_CELLS));
    let owner = universe.owner();
    // Whoever is slower keeps their cargo, there's no need to help somebody else
    match owner {
        Some(x) if x == universe.us => assert_eq!([0, CARGO], cargo),
        Some(_) => assert_eq!([CARGO, 0], cargo),
        None => panic!("Somebody should have claimed the sector"),
    }
    assert!(is_idle(&universe.app, ours));
    assert!(is_idle(&universe.app, theirs));
    assert_eq!(0, total_planned(&mut universe.app, ENERGY_CELLS));
}

#[test]
fn nothing_is_built_without_power() {
    let mut universe = TestUniverse::new_with(20, |universe, faction| {
        universe
            .stations
            .add(left(150.0, 0.0), "Construction Site", faction)
            .with_construction_site(vec![
                ConstructableModuleId::StorageModule(
                    STORAGE_MODULE_T0_ID
                );
                2
            ]);
        universe.ships.add(
            MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
            left(100.0, 0.0),
            0.0,
            "Builder",
            ShipBehaviorSaveData::AutoConstruct,
            faction,
        );
    });
    let site = single::<ConstructionSite>(&mut universe.app);
    let builder = universe.find("Builder");
    run_until(&mut universe.app, 200, "the builder", |app| {
        !get::<ConstructionSite>(app, site)
            .construction_ships
            .is_empty()
    });

    run_until(&mut universe.app, 1000, "the power outage", |app| {
        single_generator_is_dormant(app)
    });
    universe.run(5);
    assert!(is_idle(&universe.app, builder));
    let status = &get::<ConstructionSite>(&universe.app, site).status;
    assert!(matches!(status, ConstructionSiteStatus::NoPower));
    give(&mut universe.app, site, IRON, 100);
    let progress = |app: &App| get::<ConstructionSite>(app, site).current_build_progress();
    let before = progress(&universe.app);
    universe.run(500);
    assert_eq!(before, progress(&universe.app));

    universe.deliver_and_wait("Our Ship");
    run_until(&mut universe.app, 1000, "construction to continue", |app| {
        progress(app) > before
    });
}

fn single_generator_is_dormant(app: &mut App) -> bool {
    let sector = find_sector(app, LEFT_SECTOR);
    app.world().get::<Owner>(sector).is_none()
}

#[test]
fn traders_win_back_lost_sectors_on_their_own() {
    let mut universe = TestUniverse::new(1);
    universe.run(100);
    assert_eq!(None, universe.owner());

    // They don't care about sectors which never belonged to them
    universe.trade("Their Ship");
    universe.run(500);
    assert_eq!(None, universe.owner());

    universe.trade("Our Ship");
    universe.run(500);
    assert_eq!(Some(universe.us), universe.owner());
}

#[test]
fn players_decide_whether_traders_supply_a_generator() {
    let mut universe = TestUniverse::new(1);
    universe.supply(universe.us, LEFT_SECTOR, false);
    assert!(universe.suppliers().is_empty());
    for ship in ["Our Ship", "Their Ship"] {
        universe.trade(ship);
    }
    universe.run(500);
    assert_eq!(None, universe.owner());

    // Neutral sectors are there for everyone
    universe.supply(universe.them, LEFT_SECTOR, true);
    universe.run(500);
    assert_eq!(Some(universe.them), universe.owner());
    assert_eq!(vec![universe.them], universe.suppliers());

    // It's too late now
    universe.supply(universe.us, LEFT_SECTOR, true);
    assert_eq!(vec![universe.them], universe.suppliers());
}

/// They pay the same prices as everybody else.
#[test]
fn emptier_generators_pay_more() {
    let universe = |energy_cells| {
        let mut universe = TestUniverse::new(energy_cells);
        universe.run(1);
        let generator = universe.generator(LEFT_SECTOR);
        let price = get::<BuyOrders>(&universe.app, generator).orders()[&ENERGY_CELLS].price;
        let items = universe.app.world().resource::<ItemManifest>();
        (price, items[ENERGY_CELLS].price)
    };
    let (price, range) = universe(0);
    assert_eq!(range.max, price);
    // The first one is used up right away
    let (price, range) = universe(201);
    assert_eq!(range.min, price);
}

/// The solar farm is nearly empty, so its energy cells are too expensive for regular traders. But generators with a ship of
/// their own never run out of them.
#[test]
fn solar_panels_keep_sectors_running() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(40);
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
        .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)));
    universe
        .sectors
        .add(RIGHT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(40)
        .with_celestial(star);
    universe
        .gate_pairs
        .add(left(250.0, 0.0), right(-250.0, 0.0));
    universe
        .stations
        .add(right(0.0, 200.0), "Solar Farm", faction)
        .with_basic_modules()
        .with_production(3, SOLAR_PANELS_MODULE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID)
        .inventory = Some(InventorySaveData { items: Vec::new() });
    for sector in [LEFT_SECTOR, RIGHT_SECTOR] {
        let assignment = TradeAssignment::Supplier {
            building: SuppliedBuilding::Generator(sector),
            at_any_price: true,
        };
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(0.0, 50.0),
            0.0,
            "Supplier",
            ShipBehaviorSaveData::AssignedTrade { assignment },
            faction,
        );
    }

    let mut app = universe.build();
    let sectors = [LEFT_SECTOR, RIGHT_SECTOR].map(|x| find_sector(&mut app, x));
    // The energy cells they've started with last for less than four minutes
    for _ in 0..40 {
        run_ticks(&mut app, 100);
        for sector in sectors {
            assert_eq!(faction, get::<Owner>(&app, sector).faction_id);
        }
    }
}

#[test]
fn solar_panels_depend_on_the_distance_to_the_star() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
        .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)));
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(100)
        .with_celestial(star);
    for (name, distance) in [("Close", 130.0), ("Far Away", 390.0)] {
        universe
            .stations
            .add(left(0.0, distance), name, faction)
            .with_basic_modules()
            .with_production(1, SOLAR_PANELS_MODULE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID)
            .inventory = Some(InventorySaveData { items: Vec::new() });
    }

    let mut app = universe.build();
    // Enough for two runs with as much sunlight as on earth
    run_ticks(&mut app, 610);
    for (name, percent, expected) in [("Close", 163, 30), ("Far Away", 51, 10)] {
        let station = find_by_name(&mut app, name);
        assert_eq!(percent, get::<Sunlight>(&app, station).percent());
        assert_eq!(expected, stored(&app, station, ENERGY_CELLS), "{name}");
    }
}
