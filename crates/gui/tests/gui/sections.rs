//! Ships and stations have two columns, and the left one decides what's visible in the right one.

use super::*;
use common::components::task_kind::TaskKind;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_wrappers::StationEntity;
use common::types::ship_tasks::DockAtEntity;
use common::types::trade_assignment::TradeJob;
use economy::{
    BuyOrderData, BuyOrders, Inventory, PriceSetting, SellOrderData, SellOrders, TradeIntent,
    TradeOrder,
};
use game_data::{WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID};

const GOODS: &str = "Goods";
const DOCKING_BAY: &str = "Docking Bay";
const MODULES: &str = "Modules";
const ASSIGNED_SHIPS: &str = "Assigned Ships";

/// The name of a section is always visible in the left column. It's also the title of the right one if it's open.
fn is_open(app: &App, section: &str) -> bool {
    match find_all(app, section).len() {
        1 => false,
        2 => true,
        amount => panic!("{section} is there {amount} times"),
    }
}

/// Otherwise, players would have to look at the goods of one station and at the docking bay of the next one.
#[test]
fn everything_that_gets_selected_starts_with_the_most_important_section() {
    let mut app = create_app();
    let station = select(&mut app, "Our Station");
    assert!(is_open(&app, GOODS));
    click(&mut app, DOCKING_BAY);
    assert!(!is_open(&app, GOODS));
    assert!(is_open(&app, DOCKING_BAY));

    for name in ["Their Station", "Our Station"] {
        deselect(&mut app, station);
        let entity = select(&mut app, name);
        assert!(is_open(&app, GOODS), "{name}");
        click(&mut app, MODULES);
        deselect(&mut app, entity);
    }

    let ship = select(&mut app, "Our Ship");
    assert!(is_open(&app, "Tasks"));
    click(&mut app, "Cargo");
    assert!(is_open(&app, "Cargo"));
    deselect(&mut app, ship);
    select(&mut app, "Their Ship");
    assert!(is_open(&app, "Tasks"));
}

/// Players click through all of them, so the buttons shouldn't move away from the mouse.
#[test]
fn sections_do_not_move_while_switching_between_them() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    let positions = |app: &App| {
        let sections = [GOODS, DOCKING_BAY, MODULES].map(|x| find_all(app, x));
        // The one in the left column is the first one
        sections.map(|mut x| {
            x.sort_by(|a, b| a.left().total_cmp(&b.left()));
            x[0]
        })
    };
    let expected = positions(&app);
    for (index, _) in expected.iter().enumerate() {
        click_at(&mut app, expected[index].center());
        assert_eq!(expected, positions(&app));
    }
}

/// There's a single row for each of them, no matter whether the station buys it, sells it, or just happens to have some.
#[test]
fn stations_list_all_of_their_goods() {
    let mut app = create_app();
    let station = find_by_name(&mut app, "Our Station");
    let inventory = Inventory::new(1_000_000);
    let mut buy_orders = BuyOrders::default();
    let mut sell_orders = SellOrders::default();
    for item in [WAFER_ITEM_ID, IRON_ORE_ITEM_ID] {
        let order = BuyOrderData::new(20_000, PriceSetting::Fixed(1_234));
        buy_orders.orders_mut().insert(item, order);
    }
    let order = SellOrderData::new(0, PriceSetting::Fixed(5));
    sell_orders.orders_mut().insert(SILICA_ITEM_ID, order);
    let orders = (inventory, buy_orders, sell_orders);
    app.world_mut().entity_mut(station).insert(orders);
    give(&mut app, station, SILICA_ITEM_ID, 43_299);
    give(&mut app, station, WAFER_ITEM_ID, 15);
    give(&mut app, station, REFINED_METALS_ITEM_ID, 7);

    select(&mut app, "Our Station");
    let expected = [
        ["Item", "Stock", "Full", "Trade", "Price"].as_slice(),
        &["Iron Ore", "0", "Buys 20.0k", "1,234"],
        &["Wafers", "15", "Buys 19.9k", "1,234"],
        &["Silica", "43.2k", "Sells 43.2k", "5"],
        &["Refined Metals", "7", "–", "–"],
    ];
    let text = visible_text(&app);
    let start = text.iter().position(|x| *x == "Item").unwrap();
    assert_eq!(expected.concat(), text[start..]);

    // The exact numbers are still there for whoever needs them
    let silica = find_text(&app, "Silica").center();
    move_mouse(&mut app, silica);
    run_ticks(&mut app, 10);
    find_text(&app, "In stock: 43299");
}

#[test]
fn ships_tell_what_is_inside_of_their_cargo_bay() {
    let mut app = create_app();
    let ship = select(&mut app, "Our Ship");
    click(&mut app, "Cargo");
    find_text(&app, "Empty");
    give(&mut app, ship, WAFER_ITEM_ID, 2);
    give(&mut app, ship, IRON_ORE_ITEM_ID, 3);
    run_ticks(&mut app, 2);
    let names = ["Iron Ore", "Wafers"].map(|x| find_text(&app, x).top());
    assert!(names.is_sorted());

    // There's already some space reserved for these, so they have to be part of the list
    app.world_mut()
        .resource_scope::<ItemManifest, _>(|world, items| {
            let mut inventory = world.get_mut::<Inventory>(ship).unwrap();
            inventory.create_order(SILICA_ITEM_ID, TradeIntent::Buy, 7, &items);
        });
    run_ticks(&mut app, 2);
    assert_text_below(&app, "Silica", &["0", "7"]);
}

/// It should be obvious why there isn't anything to sell.
#[test]
fn stations_tell_why_nothing_is_produced() {
    let mut app = create_app_with(
        |station| {
            station.inventory = Some(InventorySaveData { items: Vec::new() });
            station.with_production(2, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID);
        },
        |_, _| {},
    );
    select(&mut app, "Our Station");
    find_text(&app, "0 of 2 running");
    click(&mut app, "Production");
    assert!(is_visible(&app, "2 idle, missing: "));
}

/// The buttons for cancelling tasks are at the right side of the window.
#[test]
fn the_window_of_ships_is_as_wide_as_their_tasks() {
    let mut app = create_app();
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let ship = select(&mut app, "Our Ship");
    enqueue(&mut app, ship, [move_to(sector, Vec2::ZERO).into()]);
    run_ticks(&mut app, 5);
    let button = |app: &App| find_text(app, "x").right();
    let short = button(&app);

    let station = find_by_name(&mut app, "Our Station");
    let name = "Station with a very long name";
    app.world_mut().entity_mut(station).insert(Name::new(name));
    let task = TaskKind::DockAtEntity {
        data: DockAtEntity {
            target: StationEntity::from(station).into(),
        },
    };
    enqueue(&mut app, ship, [task]);
    run_ticks(&mut app, 5);
    let long = button(&app);
    assert!(long > short + 20.0, "{short} {long}");
    // It would end with … if there wasn't enough space
    let text = find_text(&app, &format!("Dock at {name}"));
    assert!(text.right() < find_all(&app, "x")[1].left());

    // Otherwise, the button might move away right before the player clicks on it
    app.world_mut()
        .get_mut::<TaskQueue>(ship)
        .unwrap()
        .queue
        .pop_back();
    run_ticks(&mut app, 5);
    assert_eq!(long, button(&app));

    click(&mut app, "Cargo");
    click(&mut app, "Tasks");
    assert_eq!(short, button(&app));
}

/// Everyone with a job at our station or at the generator, and a few others.
fn create_app_with_assigned_ships() -> App {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            for name in [
                "Supplier A",
                "Supplier B",
                "Seller A",
                "Recycler A",
                "Refueler",
            ] {
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    left(100.0, 200.0),
                    0.0,
                    name.to_string(),
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    );
    let [ours, theirs] = ["Our Station", "Their Station"].map(|x| {
        let station = find_by_name(&mut app, x);
        get::<Station>(&app, station).id
    });
    let assign =
        |job: TradeJob, building| ShipRole::AssignedTrade(job.assign_to(building).unwrap());
    let recycle = |station| ShipRole::Recycle { station };
    let station = SuppliedBuilding::Station(ours);
    for (ship, role) in [
        ("Supplier A", assign(TradeJob::Supplier, station)),
        ("Supplier B", assign(TradeJob::Supplier, station)),
        ("Seller A", assign(TradeJob::Seller, station)),
        ("Recycler A", recycle(Some(ours))),
        (
            "Refueler",
            assign(TradeJob::Supplier, SuppliedBuilding::Generator(LEFT_SECTOR)),
        ),
        ("Their Ship", recycle(Some(theirs))),
        // Not assigned to anything
        ("Our Ship", recycle(None)),
    ] {
        let ship = find_by_name(&mut app, ship);
        BehaviorBuilder::from(role).build_and_replace_component(
            app.world_mut().commands().entity(ship),
            SimulationTimestamp::MAX,
        );
    }
    app.world_mut().flush();
    app
}

/// The rows also contain their entity, their speed and so on.
fn visible_ships(app: &App) -> Vec<&str> {
    let names = visible_text(app).into_iter();
    let names = names.filter_map(|x| x.split_once(" (").map(|(name, _)| name));
    names
        .filter(|x| {
            [
                "Supplier ",
                "Seller ",
                "Recycler ",
                "Refueler",
                "Our Ship",
                "Their Ship",
            ]
            .iter()
            .any(|name| x.starts_with(name))
        })
        .collect()
}

#[test]
fn stations_list_the_ships_that_are_assigned_to_them() {
    let mut app = create_app_with_assigned_ships();
    let station = select(&mut app, "Our Station");
    let [docking_bay, assigned_ships] =
        [DOCKING_BAY, ASSIGNED_SHIPS].map(|x| find_text(&app, x).top());
    assert!(docking_bay < assigned_ships);

    click(&mut app, ASSIGNED_SHIPS);
    assert!(is_open(&app, ASSIGNED_SHIPS));
    let expected = ["Supplier A", "Supplier B", "Seller A", "Recycler A"];
    assert_eq!(expected, *visible_ships(&app));
    for title in ["Supplier (2)", "Seller (1)", "Recycler (1)"] {
        find_text(&app, title);
    }
    // Nobody has this job
    assert!(!is_visible(&app, "Station Trader"));

    let seller = find_by_name(&mut app, "Seller A");
    let row = find_text(&app, &format!("Seller A ({seller})")).center();
    click_at(&mut app, row);
    assert!(app.world().get::<EntityIsSelected>(seller).is_some());
    assert!(app.world().get::<EntityIsSelected>(station).is_none());
}

#[test]
fn stations_tell_if_nobody_is_assigned_to_them() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    find_text(&app, "none");
    click(&mut app, ASSIGNED_SHIPS);
    find_text(&app, "Nobody is assigned to this building");
}

#[test]
fn generators_list_the_ships_that_are_assigned_to_them() {
    let mut app = create_app_with_assigned_ships();
    select(&mut app, GENERATOR);
    assert_eq!(["Refueler"], *visible_ships(&app));

    // It gets out of the way if nobody wants to see it
    click(&mut app, "Assigned Ships (1)");
    run_ticks(&mut app, 10);
    assert!(visible_ships(&app).is_empty());
    click(&mut app, "Assigned Ships (1)");
    run_ticks(&mut app, 10);

    let ship = find_by_name(&mut app, "Refueler");
    click(&mut app, &format!("Refueler ({ship})"));
    assert!(app.world().get::<EntityIsSelected>(ship).is_some());
}
