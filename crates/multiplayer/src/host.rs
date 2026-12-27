use crate::checksum::UniverseChecksum;
use crate::connection::Origin;
use crate::player_name::{PlayerName, clean_name, make_unique};
use crate::protocol::{
    TickData, ToClient, ToHost, connection_config, receive_from_client, send_to_clients,
    split_universe,
};
use crate::status::{JoinedPlayer, PlayerId, PlayerState, Players, RemovedPlayer};
use crate::tick_limit::limit_ticks;
use crate::version::GameVersion;
use bevy::app::{
    App, FixedUpdate, Last, Plugin, PreUpdate, RunFixedMainLoop, RunFixedMainLoopSystems,
};
use bevy::log::{error, info, warn};
use bevy::prelude::{
    Fixed, IntoScheduleConfigs, MessageReader, MessageWriter, Mut, On, OnEnter, OnExit, Real, Res,
    ResMut, Resource, State, SystemSet, Time, Virtual, World, in_state, resource_exists,
};
use bevy_renet::netcode::NetcodeServerTransport;
use bevy_renet::renet::{ClientId, ServerEvent};
use bevy_renet::{RenetReceive, RenetServer, RenetServerEvent};
use common::components::LocalPlayerFaction;
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, SimulationState};
use common::system_sets::SimulationSystems;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use save_games::create_snapshot;
use std::time::Duration;

/// How often everyone compares their universe to ours, which is once per second.
const TICKS_BETWEEN_CHECKSUMS: u32 = 10;

/// We wait for clients which are further behind than that, because their computer isn't fast enough.
/// Everything they do takes at least as long until it happens. Those with a slow connection should still fit in here.
const MAX_DELAY_IN_TICKS: u32 = 30;

/// We only stop until they are fast enough again, which might be the case for just a moment.
/// They'd appear and disappear all the time if we didn't show it for a bit longer.
const SHOW_DELAY_FOR: Duration = Duration::from_secs(2);

/// Nobody could read numbers that change during every single frame.
const LATENCY_UPDATE_INTERVAL: Duration = Duration::from_secs(1);

/// They are supposed to leave as soon as they know why.
const REFUSED_CLIENT_TIMEOUT: Duration = Duration::from_secs(10);

const REMOVED_BY_HOST: &str = "The host has removed you from the game.";

pub(crate) struct HostPlugin;
impl Plugin for HostPlugin {
    fn build(&self, app: &mut App) {
        let is_host = resource_exists::<Host>;
        app.add_observer(update_clients)
            .add_systems(
                PreUpdate,
                (receive_messages, disconnect_refused_clients)
                    .chain()
                    .after(RenetReceive)
                    .run_if(is_host),
            )
            .add_systems(
                RunFixedMainLoop,
                wait_for_clients
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                    .run_if(is_host),
            )
            .add_systems(
                FixedUpdate,
                broadcast_tick
                    .before(SimulationSystems::PlayerCommands)
                    .run_if(is_host)
                    .run_if(in_state(SimulationState::Running)),
            )
            .add_systems(
                OnEnter(SimulationState::Paused),
                broadcast_pause::<true>.run_if(is_host),
            )
            .add_systems(
                OnExit(SimulationState::Paused),
                broadcast_pause::<false>.run_if(is_host),
            )
            .add_systems(
                Last,
                // Just like saving, this happens in between two ticks
                (
                    send_universe.run_if(in_state(ApplicationState::InGame)),
                    update_players,
                )
                    .chain()
                    .in_set(HostSystems)
                    .run_if(is_host),
            )
            .add_systems(
                OnExit(ApplicationState::InGame),
                request_new_universe.run_if(is_host),
            );
    }
}

/// Tells everyone else what's new at the end of every frame, but only if we are the host.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HostSystems;

/// Exists for as long as others are able to join our universe.
///
/// We are the one who decides what happens in which tick. Clients calculate exactly the same ticks, just a bit later.
#[derive(Resource)]
pub struct Host {
    /// In the order in which they've joined, so that the list of players doesn't change all the time.
    clients: Vec<ConnectedClient>,
    removed: Vec<RemovedClient>,
    /// What everyone knows about each other, including ourselves.
    players: Players,
    latencies_updated_at: Option<Duration>,
    /// The last client that has asked for a break. Forgotten as soon as the game stops or continues.
    pause_requested_by: Option<String>,
    paused_by: Option<String>,
}

struct ConnectedClient {
    id: ClientId,
    /// Empty until it has told us about it.
    name: String,
    origin: Option<Origin>,
    state: ClientState,
    /// In milliseconds, there and back again.
    latency: Option<u32>,
    /// The last time we had to wait for it, even though it already had the universe.
    held_us_up_at: Option<Duration>,
}

struct RemovedClient {
    player: RemovedPlayer,
    origin: Option<Origin>,
}

#[derive(Debug, PartialEq)]
enum ClientState {
    /// We are still waiting for its first message.
    Unknown,
    /// Has the same version, but we don't know its name yet.
    Introduces,
    /// We've already told it why, and it's going to leave on its own.
    Refused { since: Duration },
    /// Gets a copy of ours as soon as possible.
    NeedsUniverse,
    /// The copy is on its way, or the client is still busy with loading it.
    LoadsUniverse,
    Plays {
        last_completed_tick: u32,
        /// How many of its commands we've received since the start of the last tick.
        new_commands: u32,
    },
}

impl ConnectedClient {
    /// Whether nobody else is able to continue right now.
    fn is_holding_us_up(&self, current_tick: u32) -> bool {
        match self.state {
            ClientState::Unknown | ClientState::Introduces | ClientState::Refused { .. } => false,
            ClientState::NeedsUniverse | ClientState::LoadsUniverse => true,
            ClientState::Plays {
                last_completed_tick,
                ..
            } => current_tick.saturating_sub(last_completed_tick) > MAX_DELAY_IN_TICKS,
        }
    }

    /// Returns nothing for those who aren't a part of the game.
    fn describe(&self, now: Duration) -> Option<JoinedPlayer> {
        let state = match self.state {
            ClientState::Unknown | ClientState::Introduces | ClientState::Refused { .. } => {
                return None;
            }
            ClientState::NeedsUniverse | ClientState::LoadsUniverse => PlayerState::Joins,
            ClientState::Plays { .. } => match self.held_us_up_at {
                Some(time) if now.saturating_sub(time) < SHOW_DELAY_FOR => PlayerState::FallsBehind,
                _ => PlayerState::Plays,
            },
        };
        Some(JoinedPlayer {
            id: self.id,
            name: self.name.clone(),
            latency: self.latency,
            state,
        })
    }

    fn refuse(&mut self, server: &mut RenetServer, reason: String, now: Duration) {
        info!("Client {} isn't able to play with us: {reason}", self.id);
        // It'd never get this message if we were the ones who end the connection
        send_to_clients(server, [self.id], &ToClient::Refused(reason));
        self.state = ClientState::Refused { since: now };
    }
}

impl Host {
    /// Lets others join the current universe. It's up to the caller to exchange packets with them.
    pub fn start(world: &mut World) {
        let name = clean_name(&world.resource::<PlayerName>().0);
        let state = world.get_resource::<State<SimulationState>>();
        let is_paused = state.is_some_and(|x| x.get() == &SimulationState::Paused);
        let players = Players {
            paused_by: is_paused.then(|| name.clone()),
            host: name,
            ..Default::default()
        };
        world.insert_resource(Self {
            clients: Vec::new(),
            removed: Vec::new(),
            latencies_updated_at: None,
            pause_requested_by: None,
            paused_by: players.paused_by.clone(),
            players,
        });
        world.insert_resource(RenetServer::new(connection_config()));
    }

    pub fn players(&self) -> &Players {
        &self.players
    }

    /// Everyone who isn't able to come back unless we [let them](Self::let_back_in).
    pub(crate) fn removed_players(&self) -> Vec<RemovedPlayer> {
        self.removed.iter().map(|x| x.player.clone()).collect()
    }

    /// Does nothing if we aren't the host, or if they've already left.
    pub fn remove_player(world: &mut World, id: PlayerId) {
        world.try_resource_scope(|world, mut host: Mut<Self>| {
            let now = world.resource::<Time<Real>>().elapsed();
            let mut clients = host.clients.iter_mut();
            let Some(client) = clients.find(|x| x.id == id && x.describe(now).is_some()) else {
                return;
            };
            let removed = RemovedClient {
                player: RemovedPlayer {
                    id,
                    name: client.name.clone(),
                },
                origin: client.origin,
            };
            let mut server = world.resource_mut::<RenetServer>();
            client.refuse(&mut server, REMOVED_BY_HOST.into(), now);
            host.removed.push(removed);
        });
    }

    pub(crate) fn let_back_in(&mut self, id: PlayerId) {
        let Some(player) = self.removed.iter().find(|x| x.player.id == id) else {
            return;
        };
        // Whoever shares the same origin would still keep them out
        let origin = player.origin;
        self.removed
            .retain(|x| x.player.id != id && (x.origin.is_none() || x.origin != origin));
    }

    fn is_removed(&self, origin: Option<Origin>) -> bool {
        origin.is_some() && self.removed.iter().any(|x| x.origin == origin)
    }

    fn find_name(&self, wanted: &str) -> String {
        make_unique(clean_name(wanted), |name| {
            self.players.host == name || self.clients.iter().any(|x| x.name == name)
        })
    }

    /// Everyone who either has our universe, or will have it once all messages before this one have arrived.
    fn with_universe(&self) -> impl Iterator<Item = ClientId> {
        let clients = self.clients.iter();
        clients
            .filter(|x| {
                matches!(
                    x.state,
                    ClientState::LoadsUniverse | ClientState::Plays { .. }
                )
            })
            .map(|x| x.id)
    }
}

fn update_clients(
    event: On<RenetServerEvent>,
    mut host: ResMut<Host>,
    transport: Option<Res<NetcodeServerTransport>>,
) {
    match &event.0 {
        ServerEvent::ClientConnected { client_id } => {
            info!("Client {client_id} has connected");
            host.clients.push(ConnectedClient {
                id: *client_id,
                name: String::new(),
                origin: Origin::find(transport.as_deref(), *client_id),
                state: ClientState::Unknown,
                latency: None,
                held_us_up_at: None,
            });
        }
        ServerEvent::ClientDisconnected { client_id, reason } => {
            info!("Client {client_id} has disconnected: {reason}");
            host.clients.retain(|x| x.id != *client_id);
        }
    }
}

fn receive_messages(
    mut host: ResMut<Host>,
    mut server: ResMut<RenetServer>,
    version: Res<GameVersion>,
    faction: Res<LocalPlayerFaction>,
    simulation_time: Res<SimulationTime>,
    real_time: Res<Time<Real>>,
    mut commands: MessageWriter<IssuedPlayerCommand>,
) {
    for i in 0..host.clients.len() {
        while let Some(message) = receive_from_client(&mut server, host.clients[i].id) {
            let client = &mut host.clients[i];
            let id = client.id;
            match (&mut client.state, message) {
                // Might have a different version, so it's fine if we don't understand it
                (ClientState::Refused { .. }, _) => {}
                (ClientState::Unknown, message) => match find_problem(&version, message) {
                    Some(problem) => client.refuse(&mut server, problem, real_time.elapsed()),
                    None => client.state = ClientState::Introduces,
                },
                (_, Err(error)) => {
                    error!("Disconnecting client {id}, unable to read its message: {error}");
                    server.disconnect(id);
                    break;
                }
                (ClientState::Introduces, Ok(ToHost::Join { name })) => {
                    let origin = client.origin;
                    if host.is_removed(origin) {
                        let reason = REMOVED_BY_HOST.into();
                        host.clients[i].refuse(&mut server, reason, real_time.elapsed());
                    } else {
                        let name = host.find_name(&name);
                        info!("Client {id} is called {name}");
                        host.clients[i].name = name;
                        host.clients[i].state = ClientState::NeedsUniverse;
                    }
                }
                (state @ ClientState::LoadsUniverse, Ok(ToHost::UniverseLoaded)) => {
                    *state = ClientState::Plays {
                        last_completed_tick: simulation_time.tick(),
                        new_commands: 0,
                    };
                }
                (
                    ClientState::Plays {
                        last_completed_tick,
                        ..
                    },
                    Ok(ToHost::TickCompleted(tick)),
                ) => *last_completed_tick = tick,
                (ClientState::Plays { new_commands, .. }, Ok(ToHost::Command(command))) => {
                    *new_commands += 1;
                    if let PlayerCommand::SetPaused(is_paused) = command {
                        let name = client.name.clone();
                        host.pause_requested_by = is_paused.then_some(name);
                    }
                    // Everyone shares the same faction for now
                    commands.write(IssuedPlayerCommand {
                        faction: faction.faction_id,
                        command,
                    });
                }
                (state @ ClientState::Plays { .. }, Ok(ToHost::OutOfSync)) => {
                    warn!("Client {id} has a different universe, and gets a new copy");
                    *state = ClientState::NeedsUniverse;
                }
                // These were meant for a universe that has just been replaced
                (_, Ok(_)) => {}
            }
        }
    }
}

/// Reads the first message of a client.
///
/// # Returns
/// Why it isn't able to join.
fn find_problem(version: &GameVersion, message: Result<ToHost, String>) -> Option<String> {
    match message {
        Ok(ToHost::Hello(theirs)) => version.find_problem(&theirs),
        _ => Some(format!(
            "The host uses version {} of the game, and you have a different one.",
            version.name
        )),
    }
}

/// There's only space for a limited amount of clients.
fn disconnect_refused_clients(
    host: Res<Host>,
    mut server: ResMut<RenetServer>,
    time: Res<Time<Real>>,
) {
    for client in &host.clients {
        if let ClientState::Refused { since } = client.state
            && time.elapsed().saturating_sub(since) > REFUSED_CLIENT_TIMEOUT
        {
            server.disconnect(client.id);
        }
    }
}

/// Everything stands still until they have caught up.
fn wait_for_clients(
    mut host: ResMut<Host>,
    simulation_time: Res<SimulationTime>,
    mut virtual_time: ResMut<Time<Virtual>>,
    fixed_time: Res<Time<Fixed>>,
    real_time: Res<Time<Real>>,
) {
    let mut has_to_wait = false;
    for client in &mut host.clients {
        if client.is_holding_us_up(simulation_time.tick()) {
            has_to_wait = true;
            if matches!(client.state, ClientState::Plays { .. }) {
                client.held_us_up_at = Some(real_time.elapsed());
            }
        }
    }
    if has_to_wait {
        limit_ticks(0, &mut virtual_time, &fixed_time);
    }
}

/// Tells everyone what happens during the tick that's about to start.
fn broadcast_tick(
    mut commands: MessageReader<IssuedPlayerCommand>,
    mut host: ResMut<Host>,
    mut server: ResMut<RenetServer>,
    time: Res<SimulationTime>,
    checksum: UniverseChecksum,
) {
    for client in &mut host.clients {
        if let ClientState::Plays { new_commands, .. } = &mut client.state
            && *new_commands > 0
        {
            let message = ToClient::OwnCommands(std::mem::take(new_commands));
            send_to_clients(&mut server, [client.id], &message);
        }
    }

    let is_checksum_due =
        !host.clients.is_empty() && time.tick().is_multiple_of(TICKS_BETWEEN_CHECKSUMS);
    let tick = TickData {
        commands: commands
            .read()
            .filter(|x| !matches!(x.command, PlayerCommand::SetPaused(_)))
            .cloned()
            .collect(),
        checksum: is_checksum_due.then(|| checksum.calculate()),
    };
    send_to_clients(&mut server, host.with_universe(), &ToClient::Tick(tick));
}

fn broadcast_pause<const IS_PAUSED: bool>(mut host: ResMut<Host>, mut server: ResMut<RenetServer>) {
    // If it wasn't one of them, it must have been us
    let requested_by = host.pause_requested_by.take();
    host.paused_by = IS_PAUSED.then(|| requested_by.unwrap_or_else(|| host.players.host.clone()));

    let message = ToClient::SetPaused(IS_PAUSED);
    send_to_clients(&mut server, host.with_universe(), &message);
}

/// Sends a copy to everyone who doesn't have our universe yet. We continue with the original as soon as they are ready.
fn send_universe(world: &mut World) {
    world.resource_scope(|world, mut host: Mut<Host>| {
        let clients: Vec<_> = host
            .clients
            .iter_mut()
            .filter(|x| x.state == ClientState::NeedsUniverse)
            .map(|client| {
                client.state = ClientState::LoadsUniverse;
                client.id
            })
            .collect();
        if clients.is_empty() {
            return;
        }

        let snapshot = create_snapshot(world);
        let is_paused =
            world.resource::<State<SimulationState>>().get() == &SimulationState::Paused;
        let mut server = world.resource_mut::<RenetServer>();
        let mut messages = match split_universe(&snapshot) {
            Ok(messages) => messages,
            Err(error) => {
                error!("Unable to send the universe: {error}");
                for id in clients {
                    server.disconnect(id);
                }
                return;
            }
        };
        // Universes always start unpaused
        if is_paused {
            messages.push(ToClient::SetPaused(true));
        }
        for message in messages {
            send_to_clients(&mut server, clients.iter().copied(), &message);
        }
    });
}

/// Tells everyone about it whenever something has changed.
pub(crate) fn update_players(
    mut host: ResMut<Host>,
    mut server: ResMut<RenetServer>,
    time: Res<Time<Real>>,
) {
    let host = &mut *host;
    let now = time.elapsed();
    let updated_at = host.latencies_updated_at;
    if updated_at.is_none_or(|x| now.saturating_sub(x) >= LATENCY_UPDATE_INTERVAL) {
        host.latencies_updated_at = Some(now);
        for client in &mut host.clients {
            let seconds = server.rtt(client.id);
            client.latency = (seconds > 0.0).then_some((seconds * 1000.0).round() as u32);
        }
    }

    let clients = host.clients.iter();
    let players = Players {
        host: host.players.host.clone(),
        joined: clients.filter_map(|x| x.describe(now)).collect(),
        own_id: None,
        paused_by: host.paused_by.clone(),
    };
    if host.players != players {
        for id in host.with_universe() {
            let message = ToClient::Players(Players {
                own_id: Some(id),
                ..players.clone()
            });
            send_to_clients(&mut server, [id], &message);
        }
        host.players = players;
    }
}

/// We are about to load something else.
fn request_new_universe(mut host: ResMut<Host>) {
    for client in &mut host.clients {
        if matches!(
            client.state,
            ClientState::LoadsUniverse | ClientState::Plays { .. }
        ) {
            client.state = ClientState::NeedsUniverse;
        }
    }
}
