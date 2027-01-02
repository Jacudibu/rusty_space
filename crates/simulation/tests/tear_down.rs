//! Players are able to get rid of modules, but goods and ships shouldn't suffer from that.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::{TaskInsertionMode, TearDownModuleCommand};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{DockingBay, Generator, IsDocked, StationExtensions};
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER,
};
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::ExchangeWares;
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, DOCKING_MODULE_T0_ID, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID as IRON,
    REFINED_METALS_ITEM_ID as METALS, REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID, STORAGE_MODULE_T0_ID, ShipyardModuleId,
    WAFER_ITEM_ID as WAFERS,
};
use helpers::*;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use rstest::rstest;
use test_utils::test_app::use_mock_ship_templates;
use universe_builder::station_builder::IndividualStationBuilder;

const REFINERY: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);
const SHIPYARD: ConstructableModuleId =
    ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
const STORAGE: ConstructableModuleId = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
const DOCKING: ConstructableModuleId = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);

const SHIPYARD_MODULE_T1_ID: ShipyardModuleId = ShipyardModuleId::from_name("shipyard_module_t1");

/// A single run turns this many ores into metals, and takes 20 seconds.
const ORE_PER_RUN: u32 = 5;
const METALS_PER_RUN: u32 = 13;
const TICKS_PER_RUN: usize = 200;

/// Nobody else is there, so nobody buys or sells anything.
fn create_app(
    change_station: impl FnOnce(&mut IndividualStationBuilder),
    ships: usize,
) -> (App, Entity) {
    let faction = PersistentFactionId::next();
    let mut universe =
        create_test_app().with_setup(move |app| use_mock_ship_templates(app, faction));
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(1_000_000)
        .with_generator_at(Vec2::new(-300.0, 0.0));
    let station = universe
        .stations
        .add(left(0.0, 0.0), "Station", faction)
        .with_basic_modules();
    station.inventory = Some(InventorySaveData::default());
    change_station(station);
    for i in 0..ships {
        universe.add_ship(
            TRANSPORTER,
            left(20.0, i as f32),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }

    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    run_ticks(&mut app, 1);
    (app, station)
}

fn tear_down(app: &mut App, station: Entity, module: ConstructableModuleId, amount: usize) {
    for _ in 0..amount {
        app.world_mut().write_message(TearDownModuleCommand {
            station: station.into(),
            module,
        });
    }
    run_ticks(app, 1);
}

/// All of the modules start to work right away, for as long as there's enough ore.
fn create_refineries(amount: u32, ore: u32) -> (App, Entity) {
    let add_refineries = |station: &mut IndividualStationBuilder| {
        station.with_production(
            amount,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
        station.inventory = Some(InventorySaveData {
            items: vec![(IRON, ore)],
        });
    };
    create_app(add_refineries, 0)
}

/// How many refineries there are, and how many of them are busy.
fn refineries(app: &App, station: Entity) -> Option<(u32, usize)> {
    let production = app.world().get::<ProductionFacility>(station)?;
    let module = &production.modules[&REFINED_METALS_PRODUCTION_MODULE_T0_ID.into()];
    Some((module.amount, module.running_recipes.len()))
}

fn ore_and_metals(app: &App, station: Entity) -> (u32, u32) {
    (stored(app, station, IRON), stored(app, station, METALS))
}

#[test]
fn idle_modules_go_first() {
    let (mut app, station) = create_refineries(3, ORE_PER_RUN);
    assert_eq!(Some((3, 1)), refineries(&app, station));

    tear_down(&mut app, station, REFINERY, 2);
    assert_eq!(Some((1, 1)), refineries(&app, station));
    assert_eq!((0, 0), ore_and_metals(&app, station));

    run_ticks(&mut app, TICKS_PER_RUN);
    assert_eq!(Some((1, 0)), refineries(&app, station));
    assert_eq!((0, METALS_PER_RUN), ore_and_metals(&app, station));
}

/// The remaining one still needs to finish at the same time as before.
#[test]
fn busy_modules_return_their_ingredients() {
    let (mut app, station) = create_refineries(3, 3 * ORE_PER_RUN);
    assert_eq!(Some((3, 3)), refineries(&app, station));
    run_ticks(&mut app, TICKS_PER_RUN / 2);

    tear_down(&mut app, station, REFINERY, 2);
    assert_eq!(Some((1, 1)), refineries(&app, station));
    assert_eq!((2 * ORE_PER_RUN, 0), ore_and_metals(&app, station));

    run_ticks(&mut app, TICKS_PER_RUN / 2 + 1);
    assert_eq!(
        (ORE_PER_RUN, METALS_PER_RUN),
        ore_and_metals(&app, station),
        "It should have started with the next one"
    );
    run_ticks(&mut app, 2 * TICKS_PER_RUN);
    assert_eq!((0, 3 * METALS_PER_RUN), ore_and_metals(&app, station));
}

/// Otherwise, they'd be gone together with the module that has already finished them.
#[test]
fn goods_that_are_waiting_for_some_space_are_not_lost() {
    let (mut app, station) = create_refineries(2, 2 * ORE_PER_RUN);
    // There's nothing in there, because all the ore is being used
    set_storage_space(&mut app, station, METALS, 0);
    run_ticks(&mut app, TICKS_PER_RUN + 1);
    assert_eq!(Some((2, 2)), refineries(&app, station));
    assert_eq!((0, 0), ore_and_metals(&app, station));

    tear_down(&mut app, station, REFINERY, 1);
    assert_eq!((0, METALS_PER_RUN), ore_and_metals(&app, station));
    assert_eq!(Some((1, 1)), refineries(&app, station));
    tear_down(&mut app, station, REFINERY, 1);
    assert_eq!((0, 2 * METALS_PER_RUN), ore_and_metals(&app, station));
}

#[test]
fn nobody_trades_goods_that_are_not_needed_anymore() {
    let (mut app, station) = create_refineries(2, 100);
    let is_trading = |app: &App| {
        let buys = get::<BuyOrders>(app, station).orders();
        let sells = get::<SellOrders>(app, station).orders();
        (buys.contains_key(&IRON), sells.contains_key(&METALS))
    };
    assert_eq!((true, true), is_trading(&app));
    tear_down(&mut app, station, REFINERY, 1);
    assert_eq!((true, true), is_trading(&app));

    // There's one more than necessary, just like if two players had the same idea
    tear_down(&mut app, station, REFINERY, 2);
    assert_eq!(None, refineries(&app, station));
    assert_eq!((false, false), is_trading(&app));
    assert_eq!((100, 0), ore_and_metals(&app, station));

    run_ticks(&mut app, 2 * TICKS_PER_RUN);
    assert_eq!((100, 0), ore_and_metals(&app, station));
}

/// There are enough materials for all the ships.
fn create_shipyards(modules: &[(ShipyardModuleId, u32)], queue: &[(ShipConfigId, u32)]) -> App {
    let add_shipyards = |station: &mut IndividualStationBuilder| {
        for (module, amount) in modules {
            station.with_shipyard(*amount, *module);
        }
        for (ship, amount) in queue {
            station.with_ship_order(ship.id, *amount);
        }
        station.inventory = Some(InventorySaveData {
            items: vec![(METALS, 1000), (WAFERS, 1000)],
        });
    };
    let (mut app, _) = create_app(add_shipyards, 0);
    // Ships use up all kinds of materials, but we don't want to know how much of them
    run_ticks(&mut app, 1);
    app
}

/// Ships which are under construction, and those that are going to be built after that.
fn ships(app: &App, station: Entity) -> Option<(Vec<ShipConfigId>, Vec<ShipConfigId>)> {
    let shipyard = app.world().get::<Shipyard>(station)?;
    let active = shipyard.modules.values().flat_map(|x| &x.active);
    let queue = shipyard.queue.iter().flat_map(|x| {
        let ship = [MINER, TRANSPORTER]
            .into_iter()
            .find(|y| y.id == x.template);
        vec![ship.unwrap(); x.amount.get() as usize]
    });
    Some((active.map(|x| x.ship_config).collect(), queue.collect()))
}

#[test]
fn unfinished_ships_go_back_to_the_front_of_the_queue() {
    let modules = [(SHIPYARD_MODULE_T0_ID, 2)];
    let mut app = create_shipyards(&modules, &[(MINER, 1), (TRANSPORTER, 1), (MINER, 1)]);
    let station = find_by_name(&mut app, "Station");
    let expected = (vec![MINER, TRANSPORTER], vec![MINER]);
    assert_eq!(Some(expected), ships(&app, station));
    let metals = stored(&app, station, METALS);

    tear_down(&mut app, station, SHIPYARD, 1);
    let expected = (vec![MINER], vec![TRANSPORTER, MINER]);
    assert_eq!(Some(expected), ships(&app, station));
    assert!(stored(&app, station, METALS) > metals);

    run_until(&mut app, 1000, "all ships to be built", |app| {
        count::<IsShip>(app) == 3
    });
    assert_eq!(Some((vec![], vec![])), ships(&app, station));
}

/// That's what players are going to do as soon as they are able to build something better.
#[test]
fn ships_move_on_to_the_better_module() {
    let modules = [(SHIPYARD_MODULE_T0_ID, 1), (SHIPYARD_MODULE_T1_ID, 1)];
    let mut app = create_shipyards(&modules, &[(TRANSPORTER, 1), (MINER, 1)]);
    let station = find_by_name(&mut app, "Station");
    tear_down(&mut app, station, SHIPYARD, 1);
    let expected = (vec![TRANSPORTER], vec![MINER]);
    assert_eq!(Some(expected), ships(&app, station));

    let module = &get::<Shipyard>(&app, station).modules[&SHIPYARD_MODULE_T1_ID];
    assert_eq!(1, module.active.len());
    run_until(&mut app, 1000, "all ships to be built", |app| {
        count::<IsShip>(app) == 2
    });
}

#[test]
fn nothing_is_lost_together_with_the_last_shipyard() {
    let modules = [(SHIPYARD_MODULE_T0_ID, 2)];
    let mut app = create_shipyards(&modules, &[(MINER, 5)]);
    let station = find_by_name(&mut app, "Station");
    assert!(stored(&app, station, METALS) < 1000);

    tear_down(&mut app, station, SHIPYARD, 2);
    assert_eq!(None, ships(&app, station));
    assert_eq!(1000, stored(&app, station, METALS));
    assert_eq!(1000, stored(&app, station, WAFERS));
    assert!(get::<BuyOrders>(&app, station).orders().is_empty());

    run_ticks(&mut app, 1000);
    assert_eq!(0, count::<IsShip>(&mut app));
}

#[test]
fn goods_stay_even_if_there_is_not_enough_space() {
    let (mut app, station) = create_app(
        |station| {
            station
                .with_buys(vec![METALS])
                .with_sells(vec![IRON])
                .inventory = None;
        },
        0,
    );
    let capacity = get::<Inventory>(&app, station).capacity();
    let amount = stored(&app, station, IRON);
    let limit = |app: &App| {
        let inventory = get::<Inventory>(app, station);
        inventory.get(&METALS).unwrap().storage_limit.unwrap()
    };
    let limit_before = limit(&app);
    give(&mut app, station, IRON, amount * 2);
    assert!(stored(&app, station, IRON) > amount);
    let stored_before = stored(&app, station, IRON);

    // The last one has to stay
    tear_down(&mut app, station, STORAGE, 2);
    let inventory = get::<Inventory>(&app, station);
    assert_eq!(capacity / 2, inventory.capacity());
    assert!(inventory.total_used_space() > inventory.capacity());
    assert_eq!(0, inventory.remaining_space());
    assert_eq!(stored_before, stored(&app, station, IRON));
    assert_eq!(limit_before / 2, limit(&app));

    let modules = &get::<StationExtensions>(&app, station).storage_modules;
    assert_eq!(1, modules[&STORAGE_MODULE_T0_ID]);
}

#[test]
fn docked_ships_are_not_affected() {
    let with_ore = |station: &mut IndividualStationBuilder| {
        station.with_sells(vec![IRON]).inventory = None;
    };
    let capacity = {
        let (app, station) = create_app(with_ore, 0);
        get::<DockingBay>(&app, station).capacity as usize
    };
    let (mut app, station) = create_app(with_ore, capacity);
    let docked = |app: &App| get::<DockingBay>(app, station).docked().len();
    let ships: Vec<_> = (0..capacity)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    for ship in &ships {
        let target = TypedEntity::Station(station.into());
        let task = ExchangeWares::new(target, ExchangeWareData::Buy(IRON, 1));
        command(&mut app, *ship, task, TaskInsertionMode::Append);
    }
    run_until(&mut app, 5000, "everyone to dock", |app| {
        docked(app) == capacity
    });

    // The last one has to stay
    tear_down(&mut app, station, DOCKING, 2);
    let bay = get::<DockingBay>(&app, station);
    assert_eq!(capacity / 2, bay.capacity as usize);
    assert!(!bay.has_capacity_for_more_ships());
    assert_eq!(capacity, docked(&app));

    let sector = find_sector(&mut app, LEFT_SECTOR);
    for ship in ships {
        assert!(app.world().get::<IsDocked>(ship).is_some());
        let task = move_to(sector, Vec2::new(200.0, 0.0));
        command(&mut app, ship, task, TaskInsertionMode::Append);
    }
    run_until(&mut app, 5000, "everyone to leave", |app| docked(app) == 0);
}

/// Ships only find out about this once they are there.
#[test]
fn deliveries_are_still_accepted() {
    let (mut app, station) = create_app(
        |station| {
            station
                .with_production(
                    1,
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                    REFINED_METALS_RECIPE_T0_ID,
                )
                .inventory = Some(InventorySaveData::default());
        },
        1,
    );
    let ship = find_by_name(&mut app, "Ship 0");
    give(&mut app, ship, IRON, 5);
    let target = TypedEntity::Station(station.into());
    let task = ExchangeWares::new(target, ExchangeWareData::Sell(IRON, 5));
    command(&mut app, ship, task, TaskInsertionMode::Append);
    run_ticks(&mut app, 2);
    assert!(!is_idle(&app, ship));

    tear_down(&mut app, station, REFINERY, 1);
    run_until(&mut app, 5000, "the ship to be done", |app| {
        is_idle(app, ship)
    });
    assert_eq!(5, stored(&app, station, IRON));
    assert_eq!(0, total_planned(&mut app, IRON));
}

/// Without any upkeep for them, it's cheaper to own the sector.
#[rstest]
#[case::production(REFINERY)]
#[case::shipyard(SHIPYARD)]
#[case::storage(STORAGE)]
#[case::docking(DOCKING)]
fn generators_need_less_energy(#[case] module: ConstructableModuleId) {
    let (mut app, station) = create_app(
        |station| {
            station
                .with_production(
                    1,
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                    REFINED_METALS_RECIPE_T0_ID,
                )
                .with_shipyard(1, SHIPYARD_MODULE_T0_ID);
        },
        0,
    );
    let generator = single::<Generator>(&mut app);
    let capacity =
        |app: &App| get::<BuyOrders>(app, generator).orders[&ENERGY_CELL_ITEM_ID].buy_up_to;
    let before = capacity(&app);
    tear_down(&mut app, station, module, 1);
    assert!(capacity(&app) < before);
}
