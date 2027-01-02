//! The window that adds up what all of our stations make and need.

use crate::*;
use common::components::Workforce;
use economy::BuyOrders;
use game_data::MEAL_ITEM_ID;
use persistence::data::WorkforceSaveData;

const OPEN: &str = "Supply and Demand (E)";
const SILICA: &str = "Silica";
const WAFERS: &str = "Wafers";

fn add_production(station: &mut IndividualStationBuilder, name: &str) {
    let module = ProductionModuleId::from_name(&format!("{name}_production_module_t1"));
    let recipe = RecipeId::from_name(&format!("{name}_recipe_t1"));
    station.with_production(1, module, recipe);
}

/// Silica is made in the left sector, and turns into wafers in the right one. Somebody else also makes some silica.
fn create_universe() -> App {
    create_app_with(
        |station| {
            add_production(station, "silica");
            station.workforce = WorkforceSaveData {
                happiness: 500,
                supplied_until: Vec::new(),
                declined_supplies: vec![MEAL_ITEM_ID],
            };
        },
        |universe, player| {
            (universe.sectors.add(RIGHT_SECTOR))
                .with_owner(player)
                .with_energy_cells(100);
            let stations = &mut universe.stations;
            let factory = stations.add(right(0.0, 100.0), "Our Factory", player);
            add_production(factory.with_basic_modules(), "wafers");
        },
    )
}

fn open(app: &mut App) {
    run_ticks(app, 5);
    click(app, OPEN);
}

/// The item or building only has to be in the same row as all of these numbers.
fn assert_row(app: &App, name: &str, expected: &[&str]) {
    let rows = find_all(app, name);
    for text in expected {
        let numbers = find_all(app, text);
        let is_in_row = |x: &egui::Rect| {
            let distance = |row: &egui::Rect| (row.center().y - x.center().y).abs();
            rows.iter()
                .any(|row| distance(row) < 4.0 && row.left() < x.left())
        };
        let texts = visible_text(app);
        assert!(numbers.iter().any(is_in_row), "{name} {text}: {texts:#?}");
    }
}

fn is_above(app: &App, upper: &str, lower: &str) -> bool {
    find_text(app, upper).top() < find_text(app, lower).top()
}

/// Modules are half as fast again because their workers are happy, and nobody else's station counts.
#[test]
fn goods_are_added_up_for_every_scope() {
    let mut app = create_universe();
    open(&mut app);
    // Starts with the sector in the middle of the screen
    assert_row(&app, SILICA, &["270", "+270"]);
    assert_row(&app, "Crystal Ore", &["90", "−90"]);
    assert_row(&app, "Tools", &["1", "−1"]);
    assert!(!is_visible(&app, WAFERS));
    assert!(!is_visible(&app, "Meals"), "The workers don't get any");

    click(&mut app, "Universe");
    assert_row(&app, SILICA, &["270", "20", "+250"]);
    assert_row(&app, WAFERS, &["32", "+32"]);
    assert_row(&app, "Meals", &["1", "−1"]);
    // Most of that is for the generators: 10 for each of them, and 2 for each of the 15 modules, no matter who owns them
    assert_row(&app, "Energy Cells", &["80", "−80"]);

    for (upper, lower) in [
        ("Missing", "Tools"),
        ("Tools", "Enough"),
        ("Enough", SILICA),
        (SILICA, "Raw Resources"),
        ("Raw Resources", "Crystal Ore"),
    ] {
        assert!(is_above(&app, upper, lower), "{upper} {lower}");
    }
}

#[test]
fn sectors_tell_whether_others_could_help() {
    let mut app = create_universe();
    open(&mut app);
    click(&mut app, SILICA);
    assert!(is_visible(&app, "270 more per minute than needed"));
    assert_row(&app, "Our Station", &["+270"]);
    assert_row(&app, "Other Clusters", &["−20"]);
    assert!(
        !is_visible(&app, "Rest of"),
        "There are no other sectors in its cluster"
    );

    // That's where the other clusters are
    click(&mut app, "Other Clusters");
    assert!(!is_visible(&app, "Outside of"));
    let names = |app: &App| ["Our Station", "Our Factory"].map(|x| is_visible(app, x));
    assert_eq!([false, false], names(&app));
    let left = find_name_of_sector(&mut app, LEFT_SECTOR);
    click(&mut app, &left);
    assert_eq!([true, false], names(&app));
    click(&mut app, &left);
    assert_eq!([false, false], names(&app));
}

fn find_name_of_sector(app: &mut App, coordinate: Hex) -> String {
    let mut sectors = app.world_mut().query::<(&Name, &Sector)>();
    let mut sectors = sectors.iter(app.world());
    let sector = sectors.find(|(_, x)| x.coordinate == coordinate);
    sector.unwrap().0.to_string()
}

/// Enough of it is made, but that doesn't help anyone as long as nobody delivers it.
#[test]
fn goods_which_are_wanted_right_now_are_part_of_it() {
    let mut app = create_universe();
    let factory = find_by_name(&mut app, "Our Factory");
    open(&mut app);
    click(&mut app, "Universe");
    click(&mut app, SILICA);
    assert!(is_visible(&app, "250 more per minute than needed"));

    let mut orders = app.world_mut().get_mut::<BuyOrders>(factory).unwrap();
    orders.orders.get_mut(&SILICA_ITEM_ID).unwrap().amount = 9_000;
    run_ticks(&mut app, 2);
    assert_row(&app, SILICA, &["+250", "9,000"]);
    assert!(is_visible(&app, "somebody is still waiting"));
}

#[test]
fn a_click_on_a_station_selects_it() {
    let mut app = create_universe();
    let station = find_by_name(&mut app, "Our Station");
    open(&mut app);
    click(&mut app, SILICA);
    click(&mut app, "Our Station");
    assert!(app.world().get::<EntityIsSelected>(station).is_some());
    assert!(is_visible(&app, "Change Modules"));
}

/// Both of them are at the right side of the screen.
#[test]
fn it_replaces_the_list_of_fleets() {
    let mut app = create_universe();
    open(&mut app);
    for (button, is_fleets) in [("Fleets (G)", true), (OPEN, false), ("Fleets (G)", true)] {
        click(&mut app, button);
        assert_eq!(is_fleets, is_visible(&app, "New Fleet"));
        assert_eq!(!is_fleets, is_visible(&app, "Universe"));
    }
}

#[test]
fn it_also_works_without_any_stations() {
    let mut app = create_universe();
    let nobody = PersistentFactionId::next();
    app.insert_resource(LocalPlayerFaction { faction_id: nobody });
    open(&mut app);
    assert!(is_visible(&app, "You don't have any stations yet"));
}

/// Otherwise, the same station would have different numbers in there.
#[test]
fn the_station_window_includes_the_bonus_of_happy_workers() {
    let mut app = create_universe();
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    find_in_row(&app, "Silica Production", "270", 0);

    let mut workforce = app.world_mut().get_mut::<Workforce>(station).unwrap();
    workforce.happiness = 0;
    run_ticks(&mut app, 2);
    find_in_row(&app, "Silica Production", "180", 0);
}
