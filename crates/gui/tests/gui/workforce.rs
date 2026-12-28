//! How happy the workers of a station are, and what they get.

use super::*;
use common::simulation_time::SimulationTimestamp;
use game_data::{GADGET_ITEM_ID, MEAL_ITEM_ID, TOOL_ITEM_ID};
use persistence::data::WorkforceSaveData;

const TOOLS: &str = "Tools (+33 %)";
const GADGETS: &str = "Gadgets (+33 %)";

/// There are three modules with workers.
fn create_app_with_workers() -> App {
    let add_workers = |station: &mut IndividualStationBuilder| {
        station.with_shipyard(3, SHIPYARD_MODULE_T0_ID);
        station.inventory = Some(InventorySaveData {
            items: vec![(MEAL_ITEM_ID, 30)],
        });
        station.workforce = WorkforceSaveData {
            happiness: 456,
            supplied_until: vec![(MEAL_ITEM_ID, SimulationTimestamp::from(20_000))],
            declined_supplies: vec![GADGET_ITEM_ID],
        };
    };
    create_app_with(add_workers, |_, _| {})
}

#[test]
fn stations_tell_what_their_workers_are_missing() {
    let mut app = create_app_with_workers();
    let expected = [
        "Happiness: 45 %, sinking to 33 %",
        "Everything is done 45 % faster",
        "Meals (+33 %)",
        "10 minutes left",
        TOOLS,
        "missing",
        GADGETS,
        "Buy Orders",
    ];
    for name in ["Our Station", "Their Station"] {
        let station = select(&mut app, name);
        assert_text_below(&app, "Workforce", &expected);
        deselect(&mut app, station);
    }

    let mut app = create_app();
    select(&mut app, "Our Station");
    assert!(!is_visible(&app, "Workforce"), "Nobody works there");
}

/// The game is paused, so it should look as if everything has already happened.
#[test]
fn owners_decide_what_their_workers_get() {
    let mut app = create_app_with_workers();
    let station = select(&mut app, "Our Station");
    let id = get::<Station>(&app, station).id;
    set_paused(&mut app, true);
    let missing = |app: &App| find_all(app, "missing").len();
    for (label, item, is_enabled, expected) in [
        (GADGETS, GADGET_ITEM_ID, true, 2),
        (TOOLS, TOOL_ITEM_ID, false, 1),
        (TOOLS, TOOL_ITEM_ID, true, 2),
    ] {
        click(&mut app, label);
        let command = PlayerCommand::SupplyWorkforce {
            station: id,
            item,
            is_enabled,
        };
        assert_eq!(vec![command], take_commands(&mut app));
        assert_eq!(expected, missing(&app));
    }
    deselect(&mut app, station);

    select(&mut app, "Their Station");
    click(&mut app, TOOLS);
    assert!(take_commands(&mut app).is_empty());
}

/// Players should know that before they build something.
#[test]
fn planned_stations_buy_supplies() {
    let mut app = create_app();
    app.world_mut()
        .resource_mut::<NextState<ConstructionMode>>()
        .set(ConstructionMode::On);
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, "Buys for its workers"));

    click(&mut app, "+ Shipyard");
    assert!(is_visible(&app, "Buys for its workers: "));
    assert!(!is_visible(&app, "Buys Meals"));
}
