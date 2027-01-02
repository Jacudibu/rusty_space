//! The list of everything that was below the mouse.

use super::*;
use bevy::prelude::ButtonInput;
use player_input::{ContextMenu, OpenedSelectionMenu, SelectionMenu};

const MOUSE: Vec2 = Vec2::new(800.0, 300.0);

/// Usually, a click takes care of that.
fn open_menu(app: &mut App, position: Vec2, names: &[&str]) {
    let entities = names.iter().map(|x| find_by_name(app, x)).collect();
    let mut menu = app.world_mut().resource_mut::<SelectionMenu>();
    menu.open(OpenedSelectionMenu {
        screen_position: position,
        entities,
        position: None,
        waypoints: Default::default(),
    });
    run_ticks(app, 5);
}

/// Ships are usually in front of everything else.
fn create_app_with_menu() -> App {
    let mut app = create_app();
    let names = ["Our Ship", "Our Station", "Their Ship"];
    open_menu(&mut app, MOUSE, &names);
    app
}

fn is_open(app: &App) -> bool {
    app.world().resource::<SelectionMenu>().opened().is_some()
}

/// The text on the left side of each row, without the id.
fn rows(app: &App) -> Vec<(&str, egui::Rect)> {
    let text = app.world().resource::<VisibleText>().0.iter();
    let mut rows: Vec<_> = text.map(|(x, rect)| (x.as_str(), *rect)).collect();
    let start = rows.iter().rposition(|(x, _)| x.starts_with("Select All"));
    let mut rows = rows.split_off(start.unwrap());
    rows.retain(|(x, _)| x.contains('(') && x.ends_with(')'));
    for (text, _) in &mut rows {
        if text.contains('v') {
            *text = text.rsplit_once(" (").unwrap().0;
        }
    }
    rows
}

fn click_on_row(app: &mut App, name: &str) {
    let position = rows(app).iter().find(|(x, _)| *x == name).unwrap().1;
    click_at(app, position.center());
}

fn selection(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Name, With<EntityIsSelected>>();
    let mut names: Vec<_> = query.iter(world).map(|x| x.to_string()).collect();
    names.sort();
    names
}

#[test]
fn stations_come_first() {
    let app = create_app_with_menu();
    let rows: Vec<_> = rows(&app).into_iter().map(|(x, _)| x).collect();
    let expected = [
        "Select All (3)",
        "Stations (1)",
        "Our Station",
        "Ships (2)",
        "Our Ship",
        "Their Ship",
    ];
    assert_eq!(expected.as_slice(), rows);
}

#[rstest]
#[case::station("Our Station", &["Our Station"])]
#[case::ship("Their Ship", &["Their Ship"])]
#[case::group("Ships (2)", &["Our Ship", "Their Ship"])]
#[case::everything("Select All (3)", &["Our Ship", "Our Station", "Their Ship"])]
fn a_click_selects_it(#[case] row: &str, #[case] expected: &[&str]) {
    let mut app = create_app_with_menu();
    // That's what the click on the map has already done
    select(&mut app, "Our Station");
    click_on_row(&mut app, row);
    assert_eq!(expected, selection(&mut app));
    assert!(!is_open(&app));
}

#[test]
fn a_right_click_opens_the_orders_for_it() {
    let mut app = create_app_with_menu();
    let hint = "Right click to give orders";
    assert!(!is_visible(&app, hint));
    select(&mut app, "Our Ship");
    assert!(is_visible(&app, hint));

    let row = rows(&app).into_iter().find(|(x, _)| *x == "Our Station");
    let position = row.unwrap().1.center();
    right_click_at(&mut app, position);
    assert!(!is_open(&app));
    let station = find_by_name(&mut app, "Our Station");
    let menu = app.world().resource::<ContextMenu>().opened().unwrap();
    assert_eq!(Some(station), menu.target);
    assert_eq!(Vec2::new(position.x, position.y), menu.screen_position);
    assert!(is_visible(&app, "Dock"));
    assert_eq!(vec!["Our Ship"], selection(&mut app));
}

/// The player didn't ask for the menu, so it shouldn't be in their way.
#[test]
fn the_camera_still_moves() {
    let mut app = create_app_with_menu();
    let is_pressed = |app: &App, key| app.world().resource::<ButtonInput<KeyCode>>().pressed(key);
    for (key, text) in [
        (KeyCode::KeyW, "w"),
        (KeyCode::KeyA, "a"),
        (KeyCode::KeyS, "s"),
        (KeyCode::KeyD, "d"),
    ] {
        let character = Key::Character(text.into());
        change_key(&mut app, key, character.clone(), ButtonState::Pressed);
        assert!(is_pressed(&app, key));
        change_key(&mut app, key, character, ButtonState::Released);
        assert!(!is_pressed(&app, key));
    }
    assert!(is_open(&app));

    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    assert!(!is_visible(&app, "Click on the map to place it"));
}

#[test]
fn escape_closes_the_menu_first() {
    let mut app = create_app_with_menu();
    select(&mut app, "Our Ship");
    press_escape(&mut app);
    assert!(!is_open(&app));
    assert!(!is_visible(&app, "Continue (Esc)"));
    assert_eq!(vec!["Our Ship"], selection(&mut app));
    press_escape(&mut app);
    assert!(is_visible(&app, "Continue (Esc)"));
}

/// Double clicks would end up inside of the menu otherwise.
#[rstest]
#[case::center(MOUSE)]
#[case::upper_left(Vec2::new(5.0, 5.0))]
#[case::lower_right(Vec2::new(1595.0, 1195.0))]
#[case::lower_left(Vec2::new(5.0, 1195.0))]
fn the_menu_is_next_to_the_mouse(#[case] position: Vec2) {
    let mut app = create_app();
    open_menu(&mut app, position, &["Our Station", "Our Ship"]);
    let mouse = egui::pos2(position.x, position.y);
    move_mouse(&mut app, mouse);
    run_ticks(&mut app, 3);
    let state = app.world().resource::<State<MouseCursorOverUiState>>();
    assert_eq!(&MouseCursorOverUiState::NotOverUI, state.get());
}
