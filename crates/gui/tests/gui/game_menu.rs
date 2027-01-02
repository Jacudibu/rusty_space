use crate::{
    button_bar, click, click_at, create_app, is_in_menu, is_visible, press_escape, press_key,
    send_event, take_sent, visible_text,
};
use bevy::input::keyboard::Key;
use bevy::prelude::{App, AppExit, KeyCode, State};
use bevy_egui::egui;
use common::simulation_time::SimulationTime;
use common::states::MouseCursorOverUiState;
use gui::QuicksavePath;
use multiplayer::{JoinedPlayer, MultiplayerCommand, MultiplayerStatus, PlayerState, Players};
use rstest::rstest;
use save_games::{SaveFileCommand, SaveFileStatus, SavedUntil};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::Duration;
use test_utils::helpers::run_ticks;

fn is_open(app: &App) -> bool {
    is_visible(app, "Continue (Esc)")
}

/// Everything that's displayed in addition to the frame rate, the speed of the simulation, and the buttons at the edges of the screen.
fn notices(app: &App) -> Vec<&str> {
    let mut result = visible_text(app)[2..].to_vec();
    result.retain(|x| !button_bar::ALL.contains(x) && *x != crate::evil_gates::DEV_TOOLS);
    result
}

#[rstest]
#[case::escape(|x: &mut App| press_escape(x))]
#[case::button(|x: &mut App| click(x, "Continue (Esc)"))]
#[case::click_somewhere_else(|x: &mut App| click_at(x, egui::pos2(100.0, 1100.0)))]
fn the_menu_can_be_opened_and_closed(#[case] close: fn(&mut App)) {
    let mut app = create_app();
    for _ in 0..2 {
        assert!(!is_open(&app));
        press_escape(&mut app);
        assert!(is_open(&app));
        close(&mut app);
        assert!(!is_open(&app));
    }
}

#[test]
fn nobody_clicks_on_the_map_behind_the_menu() {
    let mut app = create_app();
    let is_mouse_over_ui = |app: &mut App| {
        send_event(app, egui::Event::PointerMoved(egui::pos2(100.0, 1100.0)));
        run_ticks(app, 3);
        let state = app.world().resource::<State<MouseCursorOverUiState>>();
        state.get() == &MouseCursorOverUiState::OverUI
    };
    assert!(!is_mouse_over_ui(&mut app));
    press_escape(&mut app);
    assert!(is_mouse_over_ui(&mut app));
}

/// Escape is also the key to stop typing.
#[test]
fn the_menu_stays_open_while_typing() {
    let mut app = create_app();
    press_escape(&mut app);
    click(&mut app, "What others call you");
    press_escape(&mut app);
    assert!(is_open(&app));
    press_escape(&mut app);
    assert!(!is_open(&app));
}

#[test]
fn players_are_told_why_they_are_alone() {
    let mut app = create_app();
    let problem = "The host has left the game.";
    app.insert_resource(MultiplayerStatus::Offline(Some(problem.into())));
    run_ticks(&mut app, 5);
    assert!(is_open(&app));
    assert!(is_visible(&app, problem));

    // They'd just like to leave
    press_escape(&mut app);
    app.insert_resource(MultiplayerStatus::Offline(None));
    run_ticks(&mut app, 5);
    assert!(!is_open(&app));
}

fn playing(states: &[(&str, PlayerState)], paused_by: Option<&str>) -> MultiplayerStatus {
    let joined = states
        .iter()
        .zip(1..)
        .map(|((name, state), id)| JoinedPlayer {
            id,
            name: name.to_string(),
            latency: Some(42),
            state: *state,
        });
    MultiplayerStatus::Playing {
        players: Players {
            host: "Cleo".into(),
            joined: joined.collect(),
            own_id: Some(1),
            paused_by: paused_by.map(Into::into),
        },
    }
}

/// Otherwise, it'd look like the game has crashed.
#[rstest]
#[case::nothing(playing(&[("Anna", PlayerState::Plays)], None), &[], &[])]
#[case::paused(
    playing(&[("Anna", PlayerState::Plays)], Some("Cleo")),
    &["Paused by Cleo"],
    &["Paused by Cleo"]
)]
#[case::somebody_joins(
    playing(&[("Anna", PlayerState::Plays), ("Ben", PlayerState::Joins)], None),
    &["Waiting for Ben to load the map"],
    &["Waiting for Ben to load the map"]
)]
#[case::everything_at_once(
    playing(
        &[
            ("Anna", PlayerState::Joins),
            ("Ben", PlayerState::FallsBehind),
            ("Dora", PlayerState::Joins)
        ],
        Some("Ben")
    ),
    &["Paused by Ben", "Waiting for Anna, Dora to load the map", "Waiting for Ben to catch up"],
    &["Paused by Ben", "Waiting for Anna, Dora to load the map", "Waiting for Ben to catch up"]
)]
// These are already a part of the menu
#[case::connecting(
    MultiplayerStatus::Connecting((Ipv4Addr::LOCALHOST, 1234).into()),
    &["Connecting to 127.0.0.1:1234..."],
    &[]
)]
#[case::downloading(
    MultiplayerStatus::Downloading { progress: 0.42 },
    &["Downloading the universe (42%)..."],
    &[]
)]
fn players_always_know_why_nothing_moves(
    #[case] status: MultiplayerStatus,
    #[case] expected: &[&str],
    #[case] expected_with_menu: &[&str],
) {
    let mut app = create_app();
    app.insert_resource(status);
    run_ticks(&mut app, 5);
    assert_eq!(expected, notices(&app));

    press_escape(&mut app);
    let notices = notices(&app);
    let is_notice = |x: &&str| x.contains("Paused by") || x.contains("Waiting for");
    let notices: Vec<_> = notices.into_iter().filter(is_notice).collect();
    assert_eq!(expected_with_menu, notices);
}

/// The shortcuts work without the menu, but nobody would know whether that was successful.
#[test]
fn the_result_of_saving_is_visible_for_a_moment() {
    let mut app = create_app();
    let path = set_quicksave_path(&mut app, "notices");

    for _ in 0..2 {
        press_key(&mut app, KeyCode::F5, Key::F5);
        assert_eq!(1, take_sent::<SaveFileCommand>(&mut app).len());
        while app.world().resource::<SaveFileStatus>().is_busy() {
            app.update();
        }
        run_ticks(&mut app, 5);
        assert_eq!(["Saved!"], *notices(&app));
        run_ticks(&mut app, 50);
        assert!(notices(&app).is_empty());
    }

    // There's enough space for it in the menu
    press_escape(&mut app);
    assert!(is_visible(&app, "Saved!"));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

const TO_MAIN_MENU: &str = "Exit to Main Menu";
const TO_DESKTOP: &str = "Exit Game";

/// Every test has its own file, as they are executed at the same time.
fn set_quicksave_path(app: &mut App, test: &str) -> PathBuf {
    let directory = format!("rusty_space_{test}_{}", std::process::id());
    let path = std::env::temp_dir().join(directory).join("quicksave.ron");
    app.insert_resource(QuicksavePath(path.clone()));
    path
}

fn has_asked(app: &App) -> bool {
    is_visible(app, "Exit without Saving")
}

/// Other players mustn't stay in a universe that's about to disappear.
fn assert_has_left(app: &mut App, button: &str) {
    assert_eq!(
        [MultiplayerCommand::Leave],
        *take_sent::<MultiplayerCommand>(app)
    );
    let is_closing = !take_sent::<AppExit>(app).is_empty();
    assert_eq!(button == TO_DESKTOP, is_closing);
    assert_eq!(button == TO_MAIN_MENU, is_in_menu(app));
}

fn assert_has_stayed(app: &mut App) {
    assert!(take_sent::<MultiplayerCommand>(app).is_empty());
    assert!(take_sent::<AppExit>(app).is_empty());
    assert!(!is_in_menu(app));
}

#[rstest]
fn nobody_leaves_without_a_question(#[values(TO_MAIN_MENU, TO_DESKTOP)] button: &str) {
    let mut app = create_app();
    press_escape(&mut app);
    for close_question in [
        |x: &mut App| click(x, "Stay"),
        |x: &mut App| {
            press_escape(x);
            press_escape(x);
        },
    ] {
        click(&mut app, button);
        assert!(has_asked(&app));
        assert!(is_visible(&app, "You haven't saved this game yet."));
        close_question(&mut app);
        assert!(is_open(&app));
        assert!(!has_asked(&app));
        assert_has_stayed(&mut app);
    }

    click(&mut app, button);
    click(&mut app, "Exit without Saving");
    assert_has_left(&mut app, button);
    assert!(take_sent::<SaveFileCommand>(&mut app).is_empty());
}

#[rstest]
fn it_is_possible_to_save_right_before_leaving(
    #[values(TO_MAIN_MENU, TO_DESKTOP)] button: &str,
    #[values(true, false)] is_successful: bool,
) {
    let mut app = create_app();
    let test = format!("exit_{}_{is_successful}", button.len());
    let path = set_quicksave_path(&mut app, &test);
    if !is_successful {
        // There can't be a file at the same place
        std::fs::create_dir_all(path.join("something")).unwrap();
    }
    press_escape(&mut app);
    click(&mut app, button);
    click(&mut app, "Save and Exit");
    while app.world().resource::<SaveFileStatus>().is_busy() {
        app.update();
    }
    run_ticks(&mut app, 5);

    if is_successful {
        assert_has_left(&mut app, button);
        assert!(path.is_file());
    } else {
        assert_has_stayed(&mut app);
        assert!(is_visible(&app, "Saving failed"));
        assert!(is_visible(&app, button));
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[rstest]
#[case::just_now(5, None)]
#[case::seconds(30, Some("Your last save was 30 seconds ago."))]
#[case::minute(119, Some("Your last save was 1 minute ago."))]
#[case::minutes(3600, Some("Your last save was 60 minutes ago."))]
fn the_question_depends_on_how_much_would_get_lost(
    #[case] seconds: u64,
    #[case] expected: Option<&str>,
) {
    let mut app = create_app();
    press_escape(&mut app);
    let saved_at = Duration::from_secs(1000);
    app.insert_resource(SavedUntil(Some(saved_at)));
    let now = saved_at + Duration::from_secs(seconds);
    app.insert_resource(SimulationTime::restore(now, 0));
    click(&mut app, TO_MAIN_MENU);
    match expected {
        Some(question) => {
            assert!(is_visible(&app, question), "{:?}", visible_text(&app));
            assert_has_stayed(&mut app);
        }
        None => assert_has_left(&mut app, TO_MAIN_MENU),
    }
}

/// The universe still exists on the computer of the host.
#[test]
fn clients_do_not_have_to_save() {
    let mut app = create_app();
    app.insert_resource(playing(&[("Anna", PlayerState::Plays)], None));
    press_escape(&mut app);
    click(&mut app, TO_MAIN_MENU);
    assert_has_left(&mut app, TO_MAIN_MENU);
}
