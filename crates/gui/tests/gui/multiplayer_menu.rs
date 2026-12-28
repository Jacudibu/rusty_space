use crate::{click, create_app, is_visible, press_key, send_event, take_sent, visible_text};
use bevy::input::keyboard::Key;
use bevy::prelude::{App, KeyCode};
use bevy_egui::egui;
use gui::PlayerNamePath;
use multiplayer::{
    DEFAULT_PORT, JoinedPlayer, MultiplayerCommand, MultiplayerStatus, PlayerId, PlayerName,
    PlayerState, Players, RemovedPlayer,
};
use rstest::rstest;
use save_games::SaveFileCommand;
use std::net::Ipv4Addr;
use std::path::PathBuf;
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

const ANNA: PlayerId = 1;
const BEN: PlayerId = 2;

/// Anna and Ben have joined Cleo.
fn players(own_id: Option<PlayerId>, state_of_ben: PlayerState) -> Players {
    let joined = |id, name: &str, latency, state| JoinedPlayer {
        id,
        name: name.into(),
        latency,
        state,
    };
    Players {
        host: "Cleo".into(),
        joined: vec![
            joined(ANNA, "Anna", Some(42), PlayerState::Plays),
            joined(BEN, "Ben", Some(150), state_of_ben),
        ],
        own_id,
        paused_by: None,
    }
}

fn playing(state_of_ben: PlayerState) -> MultiplayerStatus {
    MultiplayerStatus::Playing {
        players: players(Some(ANNA), state_of_ben),
    }
}

fn hosting(players: Players, removed: &[RemovedPlayer]) -> MultiplayerStatus {
    MultiplayerStatus::Hosting {
        port: 1234,
        local_ip: Some(Ipv4Addr::new(192, 168, 0, 1).into()),
        players,
        removed: removed.into(),
    }
}

fn hosting_alone() -> MultiplayerStatus {
    let players = Players {
        host: "Cleo".into(),
        ..Default::default()
    };
    hosting(players, &[])
}

/// Every test has its own file, as they are executed at the same time.
fn set_name_path(app: &mut App, test: &str) -> PathBuf {
    let directory = format!("rusty_space_{test}_{}", std::process::id());
    let path = std::env::temp_dir().join(directory).join("name.txt");
    app.insert_resource(PlayerNamePath(path.clone()));
    path
}

#[test]
fn games_can_be_hosted_and_joined() {
    let mut app = create_app();
    let path = set_name_path(&mut app, "host_and_join");
    run_ticks(&mut app, 5);
    click(&mut app, "Multiplayer");

    for button in ["Host this game", "Join"] {
        click_and_expect(&mut app, button, &[]);
        assert!(is_visible(&app, "Everyone else needs to know your name."));
    }
    click(&mut app, "What others call you");
    send_event(&mut app, egui::Event::Text(" Anna".into()));
    click_and_expect(
        &mut app,
        "Host this game",
        &[MultiplayerCommand::Host { port: DEFAULT_PORT }],
    );
    assert!(!is_visible(&app, "Everyone else needs to know your name."));
    assert_eq!("Anna", std::fs::read_to_string(&path).unwrap());

    click_and_expect(&mut app, "Join", &[]);
    assert!(is_visible(&app, "'' is not an IP address."));

    click(&mut app, "IP address");
    send_event(&mut app, egui::Event::Text("127.0.0.1:1234".into()));
    let address = (Ipv4Addr::LOCALHOST, 1234).into();
    click_and_expect(&mut app, "Join", &[MultiplayerCommand::Join(address)]);
    assert!(!is_visible(&app, "is not an IP address."));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// Nobody wants to type it in every time.
#[rstest]
#[case::entered_the_last_time("", "Anna")]
#[case::command_line("Ben", "Ben")]
fn the_name_is_remembered(#[case] name: &str, #[case] expected: &str) {
    let mut app = create_app();
    let path = set_name_path(&mut app, &format!("remember_{expected}"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "Anna\n").unwrap();
    app.insert_resource(PlayerName(name.into()));
    run_ticks(&mut app, 5);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();

    assert_eq!(&PlayerName(expected.into()), app.world().resource());
    click(&mut app, "Multiplayer");
    assert!(is_visible(&app, expected));
}

fn click_and_expect(app: &mut App, button: &str, expected: &[MultiplayerCommand]) {
    click(app, button);
    assert_eq!(expected, take_sent::<MultiplayerCommand>(app));
}

#[rstest]
#[case::nobody_is_there(
    hosting_alone(),
    &["Cleo (you)", "Host", "Same network: 192.168.0.1", "Port: 1234", "Stop hosting"]
)]
#[case::hosting(
    hosting(players(None, PlayerState::Plays), &[]),
    &[
        "Cleo (you)", "Host", "Anna", "42 ms", "Remove", "Ben", "150 ms", "Remove",
        "Same network: 192.168.0.1", "Port: 1234", "Stop hosting"
    ]
)]
#[case::no_network(
    MultiplayerStatus::Hosting {
        port: 1234,
        local_ip: None,
        players: Players::default(),
        removed: Vec::new(),
    },
    &[" (you)", "Host", "There doesn't seem to be a network", "Port: 1234", "Stop hosting"]
)]
#[case::connecting(
    MultiplayerStatus::Connecting((Ipv4Addr::LOCALHOST, 1234).into()),
    &["Connecting to 127.0.0.1:1234...", "Cancel"]
)]
#[case::downloading(
    MultiplayerStatus::Downloading { progress: 0.42 },
    &["Downloading the universe...", "42%", "Cancel"]
)]
#[case::playing(
    playing(PlayerState::Plays),
    &["Cleo", "Host", "Anna (you)", "42 ms", "Ben", "150 ms", "Leave"]
)]
#[case::somebody_joins(
    playing(PlayerState::Joins),
    &["Cleo", "Host", "Anna (you)", "42 ms", "Ben", "Joining", "Waiting for Ben...", "Leave"]
)]
#[case::somebody_is_too_slow(
    playing(PlayerState::FallsBehind),
    &[
        "Cleo", "Host", "Anna (you)", "42 ms", "Ben", "150 ms, too slow",
        "Waiting for Ben...", "Leave"
    ]
)]
#[case::paused(
    MultiplayerStatus::Playing {
        players: Players {
            joined: Vec::new(),
            paused_by: Some("Ben".into()),
            ..players(None, PlayerState::Plays)
        }
    },
    &["Cleo (you)", "Host", "Paused by Ben", "Leave"]
)]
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
fn the_host_decides_who_is_allowed_to_play() {
    let mut app = create_app();
    let players = players(None, PlayerState::Plays);
    set_status(&mut app, hosting(players.clone(), &[]));
    // That's the one of Anna
    click_and_expect(&mut app, "Remove", &[MultiplayerCommand::Remove(ANNA)]);

    let removed = [(3, "Dora"), (4, "Emil")].map(|(id, name)| RemovedPlayer {
        id,
        name: name.into(),
    });
    set_status(&mut app, hosting(players, &removed));
    let menu = menu(&app);
    let start = menu.iter().position(|x| x.starts_with("Not")).unwrap();
    assert_eq!(
        [
            "Not allowed to join:",
            "Dora",
            "Let back in",
            "Emil",
            "Let back in"
        ],
        menu[start..start + 5]
    );
    click_and_expect(&mut app, "Let back in", &[MultiplayerCommand::LetBackIn(3)]);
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
#[case::host(hosting_alone(), true)]
#[case::client(playing(PlayerState::Plays), false)]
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
