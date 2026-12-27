//! Uses real sockets, but only within the same computer.

use crate::network::{Player, TICK, set_name};
use crate::{assert_same_universe, create_other_universe, create_universe, move_to_position};
use bevy::prelude::{App, Vec2};
use multiplayer::{GameVersion, MultiplayerCommand, MultiplayerStatus, PlayerId, RemovedPlayer};
use rstest::rstest;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use test_utils::helpers::{leave_universe, run_ticks};

/// Every update is exactly one tick in here, no matter how long it really takes.
const UPDATES_PER_SECOND: usize = 10;

struct Game {
    host: Player,
    client: Player,
    address: SocketAddr,
}

impl Game {
    /// Somebody is about to join.
    fn new(ip: impl Into<IpAddr>) -> Self {
        let mut host = create_player(create_universe());
        set_name(&mut host.app, "Anna");
        send(&mut host, MultiplayerCommand::Host { port: 0 });
        let MultiplayerStatus::Hosting { port, .. } = *host.status() else {
            panic!("{:?}", host.status());
        };
        assert_eq!(["Anna"], *names(&host));

        let address = SocketAddr::new(ip.into(), port);
        let mut client = create_player(create_other_universe());
        set_name(&mut client.app, "Ben");
        send(&mut client, MultiplayerCommand::Join(address));
        assert_eq!(&MultiplayerStatus::Connecting(address), client.status());
        Self {
            host,
            client,
            address,
        }
    }

    fn update(&mut self, updates: usize) {
        for _ in 0..updates {
            self.host.app.update();
            self.client.app.update();
        }
    }

    fn update_until(&mut self, what: &str, condition: impl Fn(&Self) -> bool) {
        for _ in 0..60 * UPDATES_PER_SECOND {
            if condition(self) {
                return;
            }
            self.update(1);
        }
        let [host, client] = [self.host.status(), self.client.status()];
        panic!("Gave up waiting for: {what}. Host: {host:?}, client: {client:?}");
    }

    fn wait_for_client(&mut self) {
        self.update_until("the client to join", |x| match x.client.status() {
            MultiplayerStatus::Playing { players } => players.waiting_for().next().is_none(),
            _ => false,
        });
        for player in [&self.host, &self.client] {
            assert_eq!(["Anna", "Ben"], *names(player));
        }
    }

    fn try_to_join(&mut self) {
        let address = self.address;
        send(&mut self.client, MultiplayerCommand::Join(address));
    }

    /// The only one who isn't the host.
    fn client_id(&self) -> PlayerId {
        self.client.players().own_id.unwrap()
    }

    fn removed_players(&self) -> &[RemovedPlayer] {
        match self.host.status() {
            MultiplayerStatus::Hosting { removed, .. } => removed,
            other => panic!("{other:?}"),
        }
    }
}

/// Everyone who's playing, according to that player.
fn names(player: &Player) -> Vec<&str> {
    let players = match player.status() {
        MultiplayerStatus::Hosting { players, .. } => players,
        MultiplayerStatus::Playing { players } => players,
        other => panic!("{other:?}"),
    };
    let joined = players.joined.iter().map(|x| x.name.as_str());
    [players.host.as_str()].into_iter().chain(joined).collect()
}

fn create_player(app: App) -> Player {
    let mut result = Player::new(app, 0);
    result.set_frame_time(TICK);
    result
}

fn send(player: &mut Player, command: MultiplayerCommand) {
    player.app.world_mut().write_message(command);
    player.app.update();
}

fn problem(player: &Player) -> Option<&str> {
    match player.status() {
        MultiplayerStatus::Offline(problem) => problem.as_deref(),
        other => panic!("{other:?}"),
    }
}

#[rstest]
#[case::ipv4(Ipv4Addr::LOCALHOST)]
#[case::ipv6(Ipv6Addr::LOCALHOST)]
fn players_connect_through_an_address(#[case] ip: impl Into<IpAddr>) {
    let ip = ip.into();
    if ip.is_ipv6() && UdpSocket::bind((ip, 0)).is_err() {
        // There are still some systems without it
        return;
    }
    let mut game = Game::new(ip);
    game.wait_for_client();
    let tick = game.host.tick();
    move_to_position(&mut game.client, "Trader 0", Vec2::new(0.0, 250.0));
    game.update(100);
    assert!(assert_same_universe(&game.host, &game.client, tick) > 5);

    // Whoever leaves keeps the universe, and the host doesn't have to wait until that's noticed
    send(&mut game.client, MultiplayerCommand::Leave);
    assert_eq!(None, problem(&game.client));
    let tick = game.host.tick();
    game.update(20);
    assert_eq!(["Anna"], *names(&game.host));
    assert!(game.host.tick() > tick + 15);
    assert!(game.client.is_paused());

    game.try_to_join();
    game.wait_for_client();
    send(&mut game.host, MultiplayerCommand::Leave);
    assert_eq!(None, problem(&game.host));
    let tick = game.host.tick();
    game.update(20);
    assert_eq!(Some("The host has left the game."), problem(&game.client));
    assert!(game.client.is_paused());
    assert_eq!(tick + 20, game.host.tick());
}

/// Same as clicking on the button to exit to the main menu.
#[test]
fn everyone_is_able_to_leave_for_the_main_menu() {
    let mut game = Game::new(Ipv4Addr::LOCALHOST);
    let leave = |player: &mut Player| {
        send(player, MultiplayerCommand::Leave);
        leave_universe(&mut player.app);
        assert_eq!(None, problem(player));
    };
    game.wait_for_client();
    leave(&mut game.client);
    game.update(20);
    assert_eq!(["Anna"], *names(&game.host));
    assert!(!game.client.is_in_game());

    // They've changed their mind
    game.try_to_join();
    game.wait_for_client();
    assert!(game.client.is_in_game());

    leave(&mut game.host);
    game.update(20);
    assert_eq!(Some("The host has left the game."), problem(&game.client));
    assert!(game.client.is_in_game());
    // There's nothing left that could be shared with others
    send(&mut game.host, MultiplayerCommand::Host { port: 0 });
    assert_eq!(None, problem(&game.host));
}

#[rstest]
#[case::other_code("2.0", 1, "The host uses version 1.0 of the game, and you have 2.0.")]
#[case::other_data(
    "1.0",
    2,
    "Your files in assets/data are different from those of the host."
)]
fn everybody_needs_the_same_version(
    #[case] name: &str,
    #[case] game_data: u64,
    #[case] expected: &str,
) {
    let mut game = Game::new(Ipv4Addr::LOCALHOST);
    game.host.app.insert_resource(GameVersion {
        name: "1.0".into(),
        game_data: 1,
    });
    send(&mut game.client, MultiplayerCommand::Leave);
    game.client.app.insert_resource(GameVersion {
        name: name.into(),
        game_data,
    });
    game.try_to_join();

    let tick = game.host.tick();
    game.update_until("the client to leave", |x| !x.client.is_client());
    assert_eq!(Some(expected), problem(&game.client));
    game.update(10);
    assert!(game.host.tick() >= tick + 10);
    assert_eq!(["Anna"], *names(&game.host));
    // It's still the universe from before, so there's no reason to stop
    assert!(!game.client.is_paused());
}

#[test]
fn removed_players_only_return_if_the_host_lets_them() {
    const REASON: Option<&str> = Some("The host has removed you from the game.");
    let mut game = Game::new(Ipv4Addr::LOCALHOST);
    game.wait_for_client();
    let id = game.client_id();
    // That's up to the host
    send(&mut game.client, MultiplayerCommand::Remove(id));
    game.update(10);
    assert_eq!(["Anna", "Ben"], *names(&game.host));

    send(&mut game.host, MultiplayerCommand::Remove(id));
    assert_eq!(["Anna"], *names(&game.host));
    let tick = game.host.tick();
    game.update(10);
    assert_eq!(REASON, problem(&game.client));
    assert!(game.client.is_paused());
    let expected = RemovedPlayer {
        id,
        name: "Ben".into(),
    };
    assert_eq!([expected], game.removed_players());

    // A different name doesn't help
    set_name(&mut game.client.app, "Somebody Else");
    game.try_to_join();
    game.update_until("the client to leave", |x| !x.client.is_client());
    assert_eq!(REASON, problem(&game.client));
    assert_eq!(["Anna"], *names(&game.host));
    // Nobody has to wait for any of this
    assert!(game.host.tick() >= tick + 10);

    send(&mut game.host, MultiplayerCommand::LetBackIn(id));
    assert!(game.removed_players().is_empty());
    set_name(&mut game.client.app, "Ben");
    game.try_to_join();
    game.wait_for_client();
}

#[test]
fn players_are_told_if_nobody_is_there() {
    // Nobody else is able to use this port in the meantime
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut player = create_player(create_other_universe());
    let address = socket.local_addr().unwrap();
    send(&mut player, MultiplayerCommand::Join(address));

    let tick = player.tick();
    run_ticks(&mut player.app, 10 * UPDATES_PER_SECOND);
    assert_eq!(&MultiplayerStatus::Connecting(address), player.status());
    assert_eq!(tick, player.tick());

    run_ticks(&mut player.app, 10 * UPDATES_PER_SECOND);
    assert_eq!(Some("The host didn't answer."), problem(&player));
    assert!(player.tick() > tick);
}

#[test]
fn two_games_are_not_able_to_use_the_same_port() {
    let game = Game::new(Ipv4Addr::LOCALHOST);
    let mut other_host = game.client;
    send(&mut other_host, MultiplayerCommand::Leave);
    let port = game.address.port();
    send(&mut other_host, MultiplayerCommand::Host { port });
    let problem = problem(&other_host).unwrap();
    assert!(
        problem.starts_with(&format!("Unable to use port {port}: ")),
        "{problem}"
    );

    // Trying it again with another one is fine
    send(&mut other_host, MultiplayerCommand::Host { port: 0 });
    let status = other_host.status();
    assert!(matches!(status, MultiplayerStatus::Hosting { .. }));
    let tick = other_host.tick();
    other_host.app.update();
    assert_eq!(tick + 1, other_host.tick());
}
