//! The buttons at the bottom of the screen.

use crate::*;

const BUILD_STATION: &str = "Build Station (V)";
const SHIP_TEMPLATES: &str = "Ship Templates (T)";
const FLEETS: &str = "Fleets (G)";
const SUPPLY_AND_DEMAND: &str = "Supply and Demand (E)";
const CLOSED_GATES: &str = "Closed Gates (Q)";
const PAUSE: &str = "Pause (Space)";
const MENU: &str = "Menu (Esc)";

/// From left to right.
pub const ALL: [&str; 7] = [
    BUILD_STATION,
    SHIP_TEMPLATES,
    FLEETS,
    SUPPLY_AND_DEMAND,
    CLOSED_GATES,
    PAUSE,
    MENU,
];

/// Buttons and shortcuts do the same thing, so it doesn't matter which one is used to go back.
#[rstest]
#[case::build_station(BUILD_STATION, KeyCode::KeyV, "v", "Click on the map to place it")]
#[case::ship_templates(SHIP_TEMPLATES, KeyCode::KeyT, "t", "New Template")]
#[case::fleets(FLEETS, KeyCode::KeyG, "g", "New Fleet")]
#[case::supply_and_demand(SUPPLY_AND_DEMAND, KeyCode::KeyE, "e", "Universe")]
#[case::closed_gates(
    CLOSED_GATES,
    KeyCode::KeyQ,
    "q",
    "All gates you've discovered are open"
)]
fn buttons_do_the_same_as_shortcuts(
    #[case] button: &str,
    #[case] key: KeyCode,
    #[case] character: &str,
    #[case] expected: &str,
) {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let use_key = |app: &mut App| {
        press_key(app, key, Key::Character(character.into()));
        run_ticks(app, 5);
    };
    let use_button = |app: &mut App| click(app, button);
    let actions: [&dyn Fn(&mut App); 4] = [&use_button, &use_button, &use_button, &use_key];
    for (i, action) in actions.iter().enumerate() {
        assert_eq!(i % 2 == 1, is_visible(&app, expected));
        action(&mut app);
    }
    assert!(!is_visible(&app, expected));
}

#[test]
fn the_game_can_be_paused() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    for is_paused in [true, false] {
        click(&mut app, PAUSE);
        let expected = PlayerCommand::SetPaused(is_paused);
        assert_eq!(vec![expected], take_commands(&mut app));
        // Nothing executes commands in here
        set_paused(&mut app, is_paused);
        run_ticks(&mut app, 2);
    }

    press_key(&mut app, KeyCode::Space, Key::Space);
    let expected = PlayerCommand::SetPaused(true);
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn the_menu_can_be_opened() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    click(&mut app, MENU);
    assert!(is_visible(&app, "Continue (Esc)"));
    press_escape(&mut app);
    assert!(!is_visible(&app, "Continue (Esc)"));
}

/// Otherwise, players would hit the wrong button.
#[test]
fn buttons_never_move() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let positions = |app: &App| ALL.map(|x| find_text(app, x));
    let expected = positions(&app);

    select(&mut app, "Our Station");
    set_paused(&mut app, true);
    click(&mut app, SHIP_TEMPLATES);
    click(&mut app, BUILD_STATION);
    assert_eq!(expected, positions(&app));
    // Its counter is right above them
    let count = find_text(&app, "x 1");
    assert!(expected.iter().all(|x| x.top() > count.bottom()));
}

#[test]
fn there_are_no_buttons_outside_of_the_game() {
    let mut app = create_app();
    app.world_mut()
        .resource_mut::<NextState<ApplicationState>>()
        .set(ApplicationState::Menu);
    run_ticks(&mut app, 5);
    assert!(ALL.iter().all(|x| !is_visible(&app, x)));
}
