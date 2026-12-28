//! Lists of everything that's selected, and of all ships inside a docking bay.

use super::*;
use bevy::prelude::{With, World};
use common::components::DockingBay;
use common::components::ship_velocity::ShipVelocity;

/// More than what fits on the screen. It's 10,000 pixels high, because there is no window.
const AMOUNT: usize = 1_500;

/// There are additional ships called "Ship 0", "Ship 1" and so on.
fn create_app_with_ships(amount: usize) -> App {
    create_app_with(
        |_| {},
        |universe, player| {
            for index in 0..amount {
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    left(100.0, 200.0),
                    0.0,
                    format!("Ship {index}"),
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    )
}

/// All ships of `create_app`, inside of our station.
fn create_app_with_docked_ships() -> App {
    let mut app = create_app();
    let station = find_by_name(&mut app, "Our Station");
    for name in ["Our Ship", "Their Ship"] {
        let ship = find_by_name(&mut app, name);
        let mut bay = app.world_mut().get_mut::<DockingBay>(station).unwrap();
        bay.restore_docked_ship(ship.into());
    }
    select(&mut app, "Our Station");
    app
}

fn select_everything_called(app: &mut App, prefix: &str) {
    let world = app.world_mut();
    let entities: Vec<_> = world
        .query_filtered::<(Entity, &Name), With<Ship>>()
        .iter(world)
        .filter(|(_, name)| name.starts_with(prefix))
        .map(|(entity, _)| entity)
        .collect();
    for entity in entities {
        world.entity_mut(entity).insert(EntityIsSelected {});
    }
    run_ticks(app, 5);
}

/// The names of everything that's selected.
fn selection(app: &mut App) -> Vec<String> {
    fn names(world: &mut World) -> Vec<String> {
        let mut query = world.query_filtered::<&Name, With<EntityIsSelected>>();
        query.iter(world).map(|x| x.to_string()).collect()
    }
    let mut result = names(app.world_mut());
    result.sort();
    result
}

/// The names inside of all visible rows, starting at the top.
fn visible_rows(app: &App) -> Vec<&str> {
    let visible_text = app.world().resource::<VisibleText>();
    let mut rows: Vec<_> = (visible_text.0.iter())
        .filter_map(|(text, position)| {
            // All of them look like "Our Ship (12v0)"
            let (name, id) = text.rsplit_once(" (")?;
            let is_id = id.starts_with(|x: char| x.is_ascii_digit()) && id.contains('v');
            is_id.then_some((name, position.top()))
        })
        .collect();
    rows.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    rows.into_iter().map(|(name, _)| name).collect()
}

fn find_row(app: &App, name: &str) -> egui::Rect {
    let visible_text = app.world().resource::<VisibleText>();
    let row = (visible_text.0.iter()).find(|(x, _)| x.starts_with(&format!("{name} (")));
    row.unwrap_or_else(|| panic!("{name} isn't visible: {:#?}", visible_rows(app)))
        .1
}

fn scroll(app: &mut App, position: egui::Pos2, distance: f32) {
    move_mouse(app, position);
    let event = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -distance),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
    };
    send_event(app, event);
    // It takes a moment, because scrolling is animated
    run_ticks(app, 20);
}

#[test]
fn players_scroll_through_long_lists() {
    let mut app = create_app_with_ships(AMOUNT);
    select_everything_called(&mut app, "Ship ");
    let rows = visible_rows(&app);
    let expected: Vec<_> = (0..rows.len()).map(|x| format!("Ship {x}")).collect();
    assert!((400..500).contains(&rows.len()), "{}", rows.len());
    assert_eq!(expected, rows);

    let position = find_row(&app, "Ship 10").center();
    scroll(&mut app, position, 1e6);
    let rows = visible_rows(&app);
    let expected: Vec<_> = (AMOUNT - rows.len()..AMOUNT)
        .map(|x| format!("Ship {x}"))
        .collect();
    assert!((400..500).contains(&rows.len()), "{}", rows.len());
    assert_eq!(expected, rows);

    let position = find_row(&app, "Ship 1490").center();
    click_at(&mut app, position);
    assert_eq!(["Ship 1490"], *selection(&mut app));
}

#[test]
fn a_new_list_starts_at_the_top() {
    let mut app = create_app_with_ships(AMOUNT);
    select_everything_called(&mut app, "Ship ");
    let position = find_row(&app, "Ship 10").center();
    scroll(&mut app, position, 1e6);

    // There's enough to scroll in here as well
    click_at(&mut app, position);
    assert_eq!(1, selection(&mut app).len());
    let selected = selection(&mut app).remove(0);
    assert_eq!([selected.as_str()], *visible_rows(&app));

    select_everything_called(&mut app, "Ship ");
    assert_eq!("Ship 0", visible_rows(&app)[0]);
}

#[test]
fn a_click_selects_only_that_ship() {
    let mut app = create_app();
    for name in ["Our Ship", "Their Ship", "Our Station"] {
        select(&mut app, name);
    }
    assert!(!is_visible(&app, "Stats"));

    // The entire row can be clicked, not just the text
    let row = find_row(&app, "Their Ship");
    click_at(&mut app, row.right_center() + egui::vec2(100.0, 0.0));
    assert_eq!(["Their Ship"], *selection(&mut app));
    assert!(is_visible(&app, "Stats"));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn docked_ships_can_be_selected() {
    let mut app = create_app_with_docked_ships();
    assert_eq!(
        ["Our Station", "Our Ship", "Their Ship"],
        *visible_rows(&app)
    );

    let position = find_row(&app, "Their Ship").center();
    click_at(&mut app, position);
    assert_eq!(["Their Ship"], *selection(&mut app));
}

/// Ships dock and undock all the time, and nobody is able to click on anything if the window jumps around.
#[test]
fn the_window_keeps_its_width_without_docked_ships() {
    let mut app = create_app_with_docked_ships();
    let width_of_window = |app: &mut App| {
        let y = find_row(app, "Our Station").center().y;
        let is_window = |x: &f32| {
            move_mouse(app, egui::pos2(*x, y));
            run_ticks(app, 2);
            let state = app.world().resource::<State<MouseCursorOverUiState>>();
            state.get() == &MouseCursorOverUiState::OverUI
        };
        (0..500)
            .step_by(10)
            .map(|x| x as f32)
            .take_while(is_window)
            .count()
            * 10
    };
    let width = width_of_window(&mut app);
    assert!(width > 200, "{width}");

    let station = find_by_name(&mut app, "Our Station");
    let bay = DockingBay::new(10, 1);
    app.world_mut().entity_mut(station).insert(bay);
    run_ticks(&mut app, 5);
    assert_eq!(["Our Station"], *visible_rows(&app));
    assert_eq!(width, width_of_window(&mut app));
}

/// There's nothing left that could be selected.
#[test]
fn destroyed_ships_are_ignored() {
    let mut app = create_app_with_docked_ships();
    let ship = find_by_name(&mut app, "Our Ship");
    app.world_mut().entity_mut(ship).despawn();
    run_ticks(&mut app, 2);

    click(&mut app, "[Destroyed]");
    assert_eq!(["Our Station"], *selection(&mut app));
}

/// Bevy moves an entity somewhere else whenever its components change, which also changes the order of queries.
#[test]
fn rows_stay_in_place_if_a_ship_changes() {
    let mut app = create_app_with_ships(5);
    select_everything_called(&mut app, "Ship ");
    let rows: Vec<_> = visible_rows(&app).into_iter().map(String::from).collect();

    let ship = find_by_name(&mut app, "Ship 1");
    let velocity = app.world_mut().entity_mut(ship).take::<ShipVelocity>();
    app.update();
    assert_eq!(rows, visible_rows(&app));
    app.world_mut().entity_mut(ship).insert(velocity.unwrap());
    app.update();
    assert_eq!(rows, visible_rows(&app));
}

/// Somebody else might take the place of the ship in between pressing the mouse button and releasing it.
#[test]
fn clicks_belong_to_the_ship_and_not_to_the_row() {
    let mut app = create_app_with_ships(3);
    for name in ["Our Station", "Ship 0", "Ship 1"] {
        select(&mut app, name);
    }
    let position = find_row(&app, "Ship 0").center();
    move_mouse(&mut app, position);
    press_mouse_button(&mut app, position, true);

    let station = find_by_name(&mut app, "Our Station");
    app.world_mut()
        .entity_mut(station)
        .remove::<EntityIsSelected>();
    select(&mut app, "Ship 2");
    assert!(find_row(&app, "Ship 1").contains(position));

    press_mouse_button(&mut app, position, false);
    run_ticks(&mut app, 5);
    assert_eq!(["Ship 0"], *selection(&mut app));
}
