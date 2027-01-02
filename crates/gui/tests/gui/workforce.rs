//! How happy the workers of a station are, and what they get.

use super::*;
use common::components::Workforce;
use common::simulation_time::SimulationTimestamp;
use game_data::{GADGET_ITEM_ID, MEAL_ITEM_ID, TOOL_ITEM_ID};
use persistence::data::WorkforceSaveData;

const WORKFORCE: &str = "Workforce";
const MEALS: &str = "Meals (+33 %)";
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
    let summary = "45 % ➡ 33 %";
    let supplies = [MEALS, "10 min", TOOLS, "missing", GADGETS];
    for name in ["Our Station", "Their Station"] {
        let station = select(&mut app, name);
        // That's enough to know whether somebody should have a closer look
        assert_text_below(&app, WORKFORCE, &[summary, "Ship Construction"]);
        click(&mut app, WORKFORCE);
        let expected = [&[summary], supplies.as_slice(), &["Ship Construction"]];
        assert_text_below(&app, WORKFORCE, &expected.concat());
        click(&mut app, WORKFORCE);
        assert!(!is_visible(&app, TOOLS));
        deselect(&mut app, station);
    }

    // Explanations only show up once the mouse has been there for a moment
    select(&mut app, "Our Station");
    let title = find_text(&app, WORKFORCE).center();
    move_mouse(&mut app, title);
    run_ticks(&mut app, 10);
    assert!(is_visible(&app, "Everything is done 45 % faster"));
    click(&mut app, WORKFORCE);
    let missing = find_text(&app, "missing").center();
    move_mouse(&mut app, missing);
    run_ticks(&mut app, 10);
    assert!(is_visible(&app, "They need 3 per minute"));

    let mut app = create_app();
    select(&mut app, "Our Station");
    assert!(!is_visible(&app, WORKFORCE), "Nobody works there");
}

/// Nobody needs to know where they are going if they are already there.
#[test]
fn happiness_has_only_one_number_once_it_stays_the_same() {
    let mut app = create_app_with_workers();
    let station = find_by_name(&mut app, "Our Station");
    let mut workforce = app.world_mut().get_mut::<Workforce>(station).unwrap();
    workforce.happiness = 333;
    select(&mut app, "Our Station");
    assert_text_below(&app, WORKFORCE, &["33 %", "Ship Construction"]);
}

/// The game is paused, so it should look as if everything has already happened.
#[test]
fn owners_decide_what_their_workers_get() {
    let mut app = create_app_with_workers();
    let station = select(&mut app, "Our Station");
    let id = get::<Station>(&app, station).id;
    set_paused(&mut app, true);
    click(&mut app, WORKFORCE);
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
    click(&mut app, WORKFORCE);
    click(&mut app, TOOLS);
    assert!(take_commands(&mut app).is_empty());
}

/// Players should know that before they build something.
#[test]
fn new_stations_buy_supplies() {
    let mut app = create_app_with_new_station();
    let assert_supplies = |app: &App, expected: &str| {
        let text = visible_text(app).into_iter();
        let mut supplies = text.filter_map(|x| x.strip_prefix("Buys for its workers: "));
        assert_eq!(Some(expected), supplies.next());
        assert!(!is_visible(app, "Buys Meals"));
    };

    add_module(&mut app, "Silica Production");
    click_in_row(&mut app, "Silica Production", "+", 0);
    assert_supplies(&app, "Gadgets, Meals, Tools");
    add_module(&mut app, "Wafer Production");
    click_in_row(&mut app, "Wafer Production", "+", 0);
    assert_supplies(&app, "Gadgets, Lab Supplies, Meals, Tools");
}
