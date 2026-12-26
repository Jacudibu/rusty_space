use crate::{
    click, click_at, create_app, is_visible, press_key, send_event, take_sent, toggle_game_menu,
    visible_text,
};
use bevy::input::keyboard::Key;
use bevy::prelude::{App, KeyCode, State};
use bevy_egui::egui;
use common::states::MouseCursorOverUiState;
use gui::QuicksavePath;
use multiplayer::{JoinedPlayer, MultiplayerStatus, PlayerState, Players};
use rstest::rstest;
use save_games::{SaveFileCommand, SaveFileStatus};
use std::net::Ipv4Addr;
use test_utils::helpers::run_ticks;

fn is_open(app: &App) -> bool {
    is_visible(app, "Continue (Esc)")
}

/// Everything that's displayed in addition to the frame rate, and to the speed of the simulation.
fn notices(app: &App) -> Vec<&str> {
    visible_text(app)[2..].to_vec()
}

#[rstest]
#[case::escape(|x: &mut App| toggle_game_menu(x))]
#[case::button(|x: &mut App| click(x, "Continue (Esc)"))]
#[case::click_somewhere_else(|x: &mut App| click_at(x, egui::pos2(100.0, 1100.0)))]
fn the_menu_can_be_opened_and_closed(#[case] close: fn(&mut App)) {
    let mut app = create_app();
    for _ in 0..2 {
        assert!(!is_open(&app));
        toggle_game_menu(&mut app);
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
    toggle_game_menu(&mut app);
    assert!(is_mouse_over_ui(&mut app));
}

/// Escape is also the key to stop typing.
#[test]
fn the_menu_stays_open_while_typing() {
    let mut app = create_app();
    toggle_game_menu(&mut app);
    click(&mut app, "IP address");
    toggle_game_menu(&mut app);
    assert!(is_open(&app));
    toggle_game_menu(&mut app);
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
    toggle_game_menu(&mut app);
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

    toggle_game_menu(&mut app);
    let notices = notices(&app);
    let is_notice = |x: &&str| x.contains("Paused by") || x.contains("Waiting for");
    let notices: Vec<_> = notices.into_iter().filter(is_notice).collect();
    assert_eq!(expected_with_menu, notices);
}

/// The shortcuts work without the menu, but nobody would know whether that was successful.
#[test]
fn the_result_of_saving_is_visible_for_a_moment() {
    let mut app = create_app();
    let directory = format!("rusty_space_notices_{}", std::process::id());
    let directory = std::env::temp_dir().join(directory);
    app.insert_resource(QuicksavePath(directory.join("quicksave.ron")));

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
    toggle_game_menu(&mut app);
    assert!(is_visible(&app, "Saved!"));
    std::fs::remove_dir_all(directory).unwrap();
}
