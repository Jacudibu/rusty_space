//! Workers use up all kinds of goods. The more of what they want is there, the happier and faster they get.

mod helpers;

use bevy::prelude::{App, Entity};
use common::commands::{SupplyWorkforceCommand, TearDownModuleCommand};
use common::components::Workforce;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER,
};
use common::types::persistent_entity_id::PersistentFactionId;
use economy::{BuyOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, GADGET_ITEM_ID as GADGETS, IRON_ORE_ITEM_ID as IRON, ItemId,
    LAB_SUPPLIES_ITEM_ID as LAB_SUPPLIES, MEAL_ITEM_ID as MEALS, REFINED_METALS_ITEM_ID as METALS,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID,
    TOOL_ITEM_ID as TOOLS, WAFER_ITEM_ID as WAFERS, WAFERS_PRODUCTION_MODULE_T0_ID,
    WAFERS_RECIPE_T0_ID,
};
use helpers::*;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use rstest::rstest;
use test_utils::test_app::use_mock_ship_templates;
use universe_builder::station_builder::IndividualStationBuilder;

const REFINERY: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);

const ONE_MINUTE: usize = 60 * 10;

/// A single run of a refinery, as long as its workers aren't any faster than usual.
const TICKS_PER_RUN: usize = 200;
const ORE_PER_RUN: u32 = 5;
const METALS_PER_RUN: u32 = 13;

fn with_refineries(station: &mut IndividualStationBuilder, amount: u32) {
    station.with_production(
        amount,
        REFINED_METALS_PRODUCTION_MODULE_T0_ID,
        REFINED_METALS_RECIPE_T0_ID,
    );
}

/// Nobody else is there, so nobody buys or sells anything.
fn create_station(
    goods: &[(ItemId, u32)],
    add_modules: impl FnOnce(&mut IndividualStationBuilder),
) -> (App, Entity) {
    let faction = PersistentFactionId::next();
    let mut universe =
        create_test_app().with_setup(move |app| use_mock_ship_templates(app, faction));
    let sector = universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    sector.with_energy_cells(1_000_000);
    let station = universe
        .stations
        .add(left(0.0, 0.0), "Station", faction)
        .with_basic_modules();
    station.inventory = Some(InventorySaveData {
        items: goods.to_vec(),
    });
    add_modules(station);

    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    (app, station)
}

fn happiness(app: &App, station: Entity) -> u32 {
    get::<Workforce>(app, station).happiness
}

fn supply(app: &mut App, station: Entity, item: ItemId, is_enabled: bool) {
    app.world_mut().write_message(SupplyWorkforceCommand {
        station: station.into(),
        item,
        is_enabled,
    });
    run_ticks(app, 1);
}

fn amount_to_buy(app: &App, station: Entity, item: ItemId) -> Option<u32> {
    let orders = get::<BuyOrders>(app, station).orders();
    orders.get(&item).map(|x| x.amount)
}

/// Food, utilities and entertainment are worth a third each.
#[rstest]
#[case::nothing(&[], 0)]
#[case::food(&[MEALS], 333)]
#[case::food_and_entertainment(&[MEALS, GADGETS], 666)]
#[case::everything(&[MEALS, TOOLS, GADGETS], 1000)]
#[case::something_for_others(&[LAB_SUPPLIES], 0)]
fn workers_want_to_have_everything(#[case] goods: &[ItemId], #[case] expected: u32) {
    let goods: Vec<_> = goods.iter().map(|x| (*x, 50)).collect();
    for before in [expected.saturating_sub(100), expected.min(900) + 100] {
        let (mut app, station) = create_station(&goods, |x| {
            with_refineries(x, 1);
            x.workforce.happiness = before;
        });
        run_ticks(&mut app, ONE_MINUTE);
        assert_eq!(expected, happiness(&app, station), "It was {before} before");
    }
}

#[test]
fn happiness_changes_slowly() {
    let goods = [(MEALS, 2), (TOOLS, 2), (GADGETS, 2)];
    let (mut app, station) = create_station(&goods, |x| with_refineries(x, 1));
    let mut history = Vec::new();
    for _ in 0..5 {
        run_ticks(&mut app, ONE_MINUTE);
        history.push(happiness(&app, station));
    }

    // There's enough for two minutes
    assert_eq!([120, 240, 120, 0, 0], *history);
}

#[rstest]
#[case::unhappy(0, 1)]
#[case::halfway(500, 1)]
#[case::happy(1000, 2)]
fn happy_workers_produce_more(#[case] happiness: u32, #[case] expected_runs: u32) {
    let goods = [(IRON, 100), (MEALS, 10), (TOOLS, 10), (GADGETS, 10)];
    let (mut app, station) = create_station(&goods, |x| {
        with_refineries(x, 1);
        x.workforce.happiness = happiness;
    });
    // The next run has already started as well
    run_ticks(&mut app, TICKS_PER_RUN + 10);
    assert_eq!(
        (
            expected_runs * METALS_PER_RUN,
            100 - (expected_runs + 1) * ORE_PER_RUN
        ),
        (stored(&app, station, METALS), stored(&app, station, IRON))
    );
}

/// How many ticks it takes to build a single ship.
fn build_time(happiness: u32) -> u32 {
    let goods = [(METALS, 500), (WAFERS, 500)];
    let (mut app, _) = create_station(&goods, |x| {
        x.with_shipyard(1, SHIPYARD_MODULE_T0_ID)
            .with_ship_order(MINER.id, 1);
        x.workforce.happiness = happiness;
    });
    let mut ticks = 0;
    while count::<IsShip>(&mut app) == 0 {
        run_ticks(&mut app, 1);
        ticks += 1;
    }
    ticks
}

#[test]
fn happy_workers_build_ships_faster() {
    let [unhappy, happy] = [0, Workforce::MAX_HAPPINESS].map(build_time);
    assert!(
        unhappy.abs_diff(happy * 2) <= 2,
        "{happy} instead of {unhappy} ticks"
    );
}

/// They also have to eat if there's nothing to do. Bigger stations need more of everything.
#[rstest]
#[case::one_module(1)]
#[case::three_modules(3)]
fn every_module_needs_its_own_supplies(#[case] modules: u32) {
    let (mut app, station) = create_station(&[(MEALS, 50)], |x| with_refineries(x, modules));
    run_ticks(&mut app, 3 * ONE_MINUTE);
    assert_eq!(50 - 3 * modules, stored(&app, station, MEALS));
}

#[test]
fn workers_only_want_their_own_utilities() {
    let goods = [(TOOLS, 50), (LAB_SUPPLIES, 50)];
    let (mut app, station) = create_station(&goods, |x| {
        with_refineries(x, 3);
        x.with_production(1, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID);
        x.workforce.happiness = 300;
    });
    run_ticks(&mut app, 2 * ONE_MINUTE);
    assert_eq!(
        [44, 48],
        [TOOLS, LAB_SUPPLIES].map(|x| stored(&app, station, x))
    );
    assert_eq!(333, happiness(&app, station));
}

#[test]
fn stations_without_workers_do_not_need_anything() {
    let (mut app, station) = create_station(&[(MEALS, 50)], |_| {});
    run_ticks(&mut app, ONE_MINUTE);
    assert_eq!(50, stored(&app, station, MEALS));
    assert_eq!(0, happiness(&app, station));
    assert_eq!(None, amount_to_buy(&app, station, MEALS));
}

#[test]
fn owners_decide_what_their_workers_get() {
    let goods = [(MEALS, 50), (TOOLS, 50)];
    let (mut app, station) = create_station(&goods, |x| {
        with_refineries(x, 1);
        x.workforce.happiness = 666;
    });
    let wants = |app: &App| {
        [MEALS, TOOLS, GADGETS].map(|x| amount_to_buy(app, station, x).is_some_and(|x| x > 0))
    };
    run_ticks(&mut app, ONE_MINUTE);
    assert_eq!([true, true, true], wants(&app));
    assert_eq!(666, happiness(&app, station));

    for item in [MEALS, GADGETS] {
        supply(&mut app, station, item, false);
    }
    assert_eq!([false, true, false], wants(&app));
    let before = [MEALS, TOOLS].map(|x| stored(&app, station, x));
    run_ticks(&mut app, 3 * ONE_MINUTE);
    let after = [MEALS, TOOLS].map(|x| stored(&app, station, x));
    assert_eq!([before[0], before[1] - 3], after);
    assert_eq!(333, happiness(&app, station));

    supply(&mut app, station, MEALS, true);
    run_ticks(&mut app, 3 * ONE_MINUTE);
    assert_eq!([true, true, false], wants(&app));
    assert!(stored(&app, station, MEALS) < before[0]);
    assert_eq!(666, happiness(&app, station));
}

/// Players shouldn't have to turn everything off again, but new workers haven't been spoiled by anyone yet.
#[test]
fn torn_down_modules_take_their_workers_with_them() {
    let (mut app, station) = create_station(&[(MEALS, 50)], |x| {
        with_refineries(x, 1);
        x.with_shipyard(1, SHIPYARD_MODULE_T0_ID);
    });
    supply(&mut app, station, GADGETS, false);
    run_ticks(&mut app, ONE_MINUTE);
    let before = happiness(&app, station);
    assert!(before > 0);

    let mut tear_down = |module| {
        app.world_mut().write_message(TearDownModuleCommand {
            station: station.into(),
            module,
        });
        run_ticks(&mut app, 10);
        get::<Workforce>(&app, station).clone()
    };
    assert!(tear_down(REFINERY).happiness > before);

    let shipyard = ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    let workforce = tear_down(shipyard);
    assert_eq!(0, workforce.happiness);
    assert!(workforce.supplied_until.is_empty());
    assert!(workforce.declined_supplies.contains(&GADGETS));
}

/// Nobody has to tell them.
#[test]
fn traders_deliver_supplies() {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app();
    let sector = universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    sector.with_energy_cells(1_000_000);
    let refinery = universe
        .stations
        .add(left(-150.0, 0.0), "Refinery", faction)
        .with_basic_modules();
    refinery.inventory = Some(InventorySaveData::default());
    with_refineries(refinery, 1);
    universe
        .stations
        .add(left(150.0, 0.0), "Kitchen", faction)
        .with_basic_modules()
        .with_sells(vec![MEALS])
        .inventory = Some(InventorySaveData {
        items: vec![(MEALS, 100)],
    });
    universe.ships.add(
        TRANSPORTER,
        left(0.0, 0.0),
        0.0,
        "Trader",
        ShipBehaviorSaveData::AutoTrade,
        faction,
    );

    let mut app = universe.build();
    let refinery = find_by_name(&mut app, "Refinery");
    run_until(&mut app, 10 * ONE_MINUTE, "the workers to eat", |app| {
        happiness(app, refinery) > 0
    });
    assert!(stored(&app, refinery, MEALS) > 0);
}
