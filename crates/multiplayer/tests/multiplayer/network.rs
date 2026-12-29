//! Runs multiple games at once, all of which are connected through a network that isn't any better than the real one.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::{
    App, FixedLast, IntoScheduleConfigs, OnEnter, ResMut, Resource, State, World, in_state,
};
use bevy::time::TimeUpdateStrategy;
use bevy_renet::renet::ClientId;
use bevy_renet::{RenetClient, RenetServer};
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, SimulationState};
use multiplayer::{
    Client, GameVersion, Host, MultiplayerPlugin, MultiplayerStatus, OutOfSyncDirectory,
    PlayerName, Players,
};
use persistence::data::UniverseSaveData;
use player_commands::{
    PendingCommands, PlayerCommand, PlayerCommandWriter, PlayerCommandsPlugin, SentCommand,
};
use rand::rngs::ChaCha8Rng;
use rand::{RngExt, SeedableRng};
use save_games::create_snapshot;
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;
use test_utils::test_app::TestApp;

pub const TICK: u64 = 100;

/// That's not a lot, but tests with a higher frame rate would take a lot longer.
pub const MILLISECONDS_PER_FRAME: u64 = 30;

/// How often [Snapshots] are created.
const TICKS_BETWEEN_SNAPSHOTS: u32 = 10;

/// What the universe looked like after some of its ticks.
#[derive(Resource, Default)]
pub struct Snapshots(pub BTreeMap<u32, UniverseSaveData>);

fn remember_snapshot(world: &mut World) {
    let tick = world.resource::<SimulationTime>().tick();
    if tick.is_multiple_of(TICKS_BETWEEN_SNAPSHOTS) {
        let snapshot = create_snapshot(world);
        world.resource_mut::<Snapshots>().0.insert(tick, snapshot);
    }
}

/// How many times somebody had to look at the loading screen.
#[derive(Resource, Default)]
struct LoadedUniverses(usize);

/// An app with everything that's required to play with others.
pub fn create_test_app() -> TestApp {
    let version = GameVersion {
        name: "Test".into(),
        game_data: 0,
    };
    TestApp::default()
        .with_threads()
        .with_one_tick_per_update()
        .with_setup(move |app| {
            app.add_plugins((
                SimulationPlugin,
                ShipAiPlugin,
                PlayerCommandsPlugin,
                MultiplayerPlugin { version },
            ))
            .init_resource::<Snapshots>()
            .init_resource::<LoadedUniverses>()
            .add_systems(
                OnEnter(ApplicationState::InGame),
                |mut loaded: ResMut<LoadedUniverses>| loaded.0 += 1,
            )
            .add_systems(
                FixedLast,
                remember_snapshot.run_if(in_state(SimulationState::Running)),
            );
        })
}

#[derive(Copy, Clone, Debug)]
pub struct Quality {
    /// How many milliseconds a packet needs from one computer to another one.
    pub latency: u64,
    /// Up to this many milliseconds are added on top of that, different for every packet.
    pub jitter: u64,
    /// How many percent of all packets disappear.
    pub lost_packets: u32,
}

impl Quality {
    pub const PERFECT: Self = Self {
        latency: 0,
        jitter: 0,
        lost_packets: 0,
    };
}

pub struct Player {
    pub app: App,
    next_frame: u64,
    milliseconds_per_frame: u64,
}

impl Player {
    pub fn new(app: App, now: u64) -> Self {
        let mut result = Self {
            app,
            next_frame: now,
            milliseconds_per_frame: 0,
        };
        result.set_frame_time(MILLISECONDS_PER_FRAME);
        result
    }

    /// Returns whether there was a new frame.
    fn update_if_due(&mut self, now: u64) -> bool {
        if self.next_frame > now {
            return false;
        }
        self.next_frame += self.milliseconds_per_frame;
        self.app.update();
        true
    }

    pub fn set_frame_time(&mut self, milliseconds: u64) {
        self.milliseconds_per_frame = milliseconds;
        let strategy = TimeUpdateStrategy::ManualDuration(Duration::from_millis(milliseconds));
        self.app.insert_resource(strategy);
    }

    pub fn tick(&self) -> u32 {
        self.app.world().resource::<SimulationTime>().tick()
    }

    pub fn is_in_game(&self) -> bool {
        self.app.world().resource::<State<ApplicationState>>().get() == &ApplicationState::InGame
    }

    pub fn is_paused(&self) -> bool {
        let state = self.app.world().get_resource::<State<SimulationState>>();
        state.is_some_and(|x| x.get() == &SimulationState::Paused)
    }

    pub fn is_client(&self) -> bool {
        self.app.world().contains_resource::<Client>()
    }

    pub fn status(&self) -> &MultiplayerStatus {
        self.app.world().resource()
    }

    /// What we know about everyone else, no matter whether we are the host.
    pub fn players(&self) -> &Players {
        if let Some(host) = self.app.world().get_resource::<Host>() {
            return host.players();
        }
        match self.status() {
            MultiplayerStatus::Playing { players } => players,
            other => panic!("{other:?}"),
        }
    }

    /// Same as clicking on a button.
    pub fn send(&mut self, command: PlayerCommand) -> SentCommand {
        let world = self.app.world_mut();
        world
            .run_system_once(move |mut writer: PlayerCommandWriter| writer.send(command.clone()))
            .unwrap()
    }

    pub fn is_pending(&self, command: SentCommand) -> bool {
        let pending = self.app.world().resource::<PendingCommands>();
        pending.contains(command)
    }

    pub fn loaded_universes(&self) -> usize {
        self.app.world().resource::<LoadedUniverses>().0
    }

    pub fn snapshots(&self) -> &BTreeMap<u32, UniverseSaveData> {
        &self.app.world().resource::<Snapshots>().0
    }
}

struct Packet {
    arrives_at: u64,
    client: ClientId,
    is_for_host: bool,
    payload: Vec<u8>,
}

/// Everything that's still on its way.
struct Packets {
    packets: Vec<Packet>,
    rng: ChaCha8Rng,
}

impl Packets {
    fn send(
        &mut self,
        now: u64,
        quality: Quality,
        client: ClientId,
        is_for_host: bool,
        payloads: Vec<Vec<u8>>,
    ) {
        for payload in payloads {
            if self.rng.random_range(0..100) < quality.lost_packets {
                continue;
            }
            let jitter = self.rng.random_range(0..=quality.jitter);
            self.packets.push(Packet {
                arrives_at: now + quality.latency + jitter,
                client,
                is_for_host,
                payload,
            });
        }
    }
}

pub struct Network {
    pub host: Player,
    pub clients: BTreeMap<ClientId, Player>,
    quality: Quality,
    packets: Packets,
    now: u64,
}

impl Network {
    pub fn new(mut host: App, quality: Quality) -> Self {
        set_name(&mut host, "Host");
        Host::start(host.world_mut());
        Self {
            host: Player::new(host, 0),
            clients: BTreeMap::new(),
            quality,
            packets: Packets {
                packets: Vec::new(),
                rng: ChaCha8Rng::seed_from_u64(42),
            },
            now: 0,
        }
    }

    /// All of them have the same name, unless there's already another one.
    pub fn join(&mut self, id: ClientId, mut app: App) {
        let world = app.world_mut();
        if world.resource::<PlayerName>().0.is_empty() {
            set_name(&mut app, "Friend");
        }
        Client::start(app.world_mut());
        app.world_mut()
            .resource_mut::<RenetClient>()
            .set_connected();
        let mut server = self.host.app.world_mut().resource_mut::<RenetServer>();
        server.add_connection(id);
        self.clients.insert(id, Player::new(app, self.now));
    }

    /// Nobody gets to say goodbye.
    pub fn disconnect(&mut self, id: ClientId) {
        self.packets.packets.retain(|x| x.client != id);
        let client = self.clients.get_mut(&id).unwrap();
        let mut connection = client.app.world_mut().resource_mut::<RenetClient>();
        connection.disconnect_due_to_transport();
        let mut server = self.host.app.world_mut().resource_mut::<RenetServer>();
        server.remove_connection(id);
    }

    pub fn client(&mut self, id: ClientId) -> &mut Player {
        self.clients.get_mut(&id).unwrap()
    }

    pub fn run(&mut self, milliseconds: u64) {
        let end = self.now + milliseconds;
        while self.now < end {
            self.deliver_packets();
            for (id, client) in &mut self.clients {
                if client.update_if_due(self.now)
                    && let Some(mut connection) = client.app.world_mut().get_resource_mut()
                {
                    let connection: &mut RenetClient = &mut connection;
                    let payloads = connection.get_packets_to_send();
                    self.packets
                        .send(self.now, self.quality, *id, true, payloads);
                }
            }
            if self.host.update_if_due(self.now) {
                let mut server = self.host.app.world_mut().resource_mut::<RenetServer>();
                for id in server.clients_id() {
                    let payloads = server.get_packets_to_send(id).unwrap();
                    self.packets
                        .send(self.now, self.quality, id, false, payloads);
                }
            }
            self.now += 1;
        }
    }

    pub fn run_until(&mut self, what: &str, condition: impl Fn(&Self) -> bool) {
        for _ in 0..60 * 1000 {
            if condition(self) {
                return;
            }
            self.run(1);
        }
        panic!("Gave up waiting for: {what}");
    }

    /// Until all of them play in the same universe.
    pub fn wait_for_clients(&mut self) {
        self.run_until("everyone to join", |x| {
            let mut clients = x.clients.values();
            clients.all(|client| match client.status() {
                MultiplayerStatus::Playing { players } => {
                    client.is_in_game()
                        && players.joined.len() == x.clients.len()
                        && players.waiting_for().next().is_none()
                }
                _ => false,
            })
        });
        self.run(5 * TICK);
    }

    fn deliver_packets(&mut self) {
        let now = self.now;
        for packet in self.packets.packets.extract_if(.., |x| x.arrives_at <= now) {
            if packet.is_for_host {
                let mut server = self.host.app.world_mut().resource_mut::<RenetServer>();
                let _ = server.process_packet_from(&packet.payload, packet.client);
            } else if let Some(client) = self.clients.get_mut(&packet.client)
                && let Some(mut connection) =
                    client.app.world_mut().get_resource_mut::<RenetClient>()
            {
                connection.process_packet(&packet.payload);
            }
        }
    }
}

pub fn set_name(app: &mut App, name: &str) {
    app.insert_resource(PlayerName(name.into()));
}

/// Every test uses its own directory, as they are executed at the same time.
pub struct TestDirectory(pub PathBuf);

impl TestDirectory {
    pub fn new(name: &str, app: &mut App) -> Self {
        let name = format!("rusty_space_{name}_{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        app.insert_resource(OutOfSyncDirectory(path.clone()));
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
