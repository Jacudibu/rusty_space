use crate::{click, create_app, is_visible, press_key, send_event, take_sent, visible_text};
use bevy::input::keyboard::Key;
use bevy::prelude::{App, KeyCode};
use bevy_egui::egui;
use multiplayer::{DEFAULT_PORT, MultiplayerCommand, MultiplayerStatus, Players};
use rstest::rstest;
use save_games::SaveFileCommand;
use std::net::Ipv4Addr;
use test_utils::helpers::run_ticks;

fn set_status(app: &mut App, status: MultiplayerStatus) {
    app.insert_resource(status);
    run_ticks(app, 5);
}

/// All text below the buttons for saving and loading.
fn menu(app: &App) -> Vec<&str> {
    let text = visible_text(app);
    let start = text.iter().position(|x| *x == "Load (F9)").unwrap();
    text[start + 1..].to_vec()
}

fn playing(total: u32, waiting_for: u32) -> MultiplayerStatus {
    MultiplayerStatus::Playing {
        players: Players { total, waiting_for },
    }
}

fn hosting(local_ip: Option<Ipv4Addr>) -> MultiplayerStatus {
    MultiplayerStatus::Hosting {
        port: 1234,
        local_ip: local_ip.map(Into::into),
        players: Players::ONLY_HOST,
    }
}

#[test]
fn games_can_be_hosted_and_joined() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    click(&mut app, "Multiplayer");

    click_and_expect(
        &mut app,
        "Host this game",
        &[MultiplayerCommand::Host { port: DEFAULT_PORT }],
    );

    click_and_expect(&mut app, "Join", &[]);
    assert!(is_visible(&app, "'' is not an IP address."));

    click(&mut app, "IP address");
    send_event(&mut app, egui::Event::Text("127.0.0.1:1234".into()));
    let address = (Ipv4Addr::LOCALHOST, 1234).into();
    click_and_expect(&mut app, "Join", &[MultiplayerCommand::Join(address)]);
    assert!(!is_visible(&app, "is not an IP address."));
}

fn click_and_expect(app: &mut App, button: &str, expected: &[MultiplayerCommand]) {
    click(app, button);
    assert_eq!(expected, take_sent::<MultiplayerCommand>(app));
}

#[rstest]
#[case::nobody_is_there(
    hosting(Some(Ipv4Addr::new(192, 168, 0, 1))),
    &["Nobody else is here", "Same network: 192.168.0.1", "Port: 1234", "Stop hosting"]
)]
#[case::no_network(
    hosting(None),
    &["Nobody else is here", "There doesn't seem to be a network", "Port: 1234", "Stop hosting"]
)]
#[case::connecting(
    MultiplayerStatus::Connecting((Ipv4Addr::LOCALHOST, 1234).into()),
    &["Connecting to 127.0.0.1:1234...", "Cancel"]
)]
#[case::downloading(
    MultiplayerStatus::Downloading { progress: 0.42 },
    &["Downloading the universe...", "42%", "Cancel"]
)]
#[case::playing(playing(2, 0), &["2 players", "Leave"])]
#[case::waiting(playing(3, 1), &["3 players", "Waiting for 1 of them...", "Leave"])]
fn players_see_what_is_going_on(#[case] status: MultiplayerStatus, #[case] expected: &[&str]) {
    let mut app = create_app();
    set_status(&mut app, status);
    assert_eq!(expected, menu(&app));
    click_and_expect(
        &mut app,
        expected.last().unwrap(),
        &[MultiplayerCommand::Leave],
    );
}

#[test]
fn problems_are_displayed_right_away() {
    let mut app = create_app();
    let problem = "The host has left the game.";
    set_status(&mut app, MultiplayerStatus::Offline(Some(problem.into())));
    assert_eq!(["Multiplayer", problem], *menu(&app));
}

/// Clients would end up in another universe than everyone else.
#[rstest]
#[case::host(hosting(None), true)]
#[case::client(playing(2, 0), false)]
fn only_the_host_is_able_to_load(
    #[case] status: MultiplayerStatus,
    #[case] expected: bool,
    #[values(true, false)] use_button: bool,
) {
    let mut app = create_app();
    set_status(&mut app, status);
    if use_button {
        click(&mut app, "Load (F9)");
    } else {
        press_key(&mut app, KeyCode::F9, Key::F9);
    }
    let commands = take_sent::<SaveFileCommand>(&mut app);
    let is_loading = matches!(*commands, [SaveFileCommand::Load(_)]);
    assert_eq!(expected, is_loading);
    assert_eq!(expected, !commands.is_empty());
}
