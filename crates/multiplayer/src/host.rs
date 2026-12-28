use crate::checksum::UniverseChecksum;
use crate::protocol::{
    TickData, ToClient, ToHost, connection_config, receive_from_client, send_to_clients,
    split_universe,
};
use crate::status::Players;
use crate::tick_limit::limit_ticks;
use crate::version::GameVersion;
use bevy::app::{
    App, FixedUpdate, Last, Plugin, PreUpdate, RunFixedMainLoop, RunFixedMainLoopSystems,
};
use bevy::log::{error, info, warn};
use bevy::prelude::{
    Fixed, IntoScheduleConfigs, MessageReader, MessageWriter, Mut, On, OnEnter, OnExit, Res,
    ResMut, Resource, State, Time, Virtual, World, in_state, resource_exists,
};
use bevy_renet::renet::{ClientId, ServerEvent};
use bevy_renet::{RenetReceive, RenetServer, RenetServerEvent};
use common::components::LocalPlayerFaction;
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, SimulationState};
use common::system_sets::SimulationSystems;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use save_games::create_snapshot;
use std::collections::BTreeMap;

/// How often everyone compares their universe to ours, which is once per second.
const TICKS_BETWEEN_CHECKSUMS: u32 = 10;

/// We wait for clients which are further behind than that, because their computer isn't fast enough.
/// Everything they do takes at least as long until it happens. Those with a slow connection should still fit in here.
const MAX_DELAY_IN_TICKS: u32 = 30;

pub(crate) struct HostPlugin;
impl Plugin for HostPlugin {
    fn build(&self, app: &mut App) {
        let is_host = resource_exists::<Host>;
        app.add_observer(update_clients)
            .add_systems(
                PreUpdate,
                receive_messages.after(RenetReceive).run_if(is_host),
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
                    broadcast_players,
                )
                    .chain()
                    .run_if(is_host),
            )
            .add_systems(
                OnExit(ApplicationState::InGame),
                request_new_universe.run_if(is_host),
            );
    }
}

/// Exists for as long as others are able to join our universe.
///
/// We are the one who decides what happens in which tick. Clients calculate exactly the same ticks, just a bit later.
#[derive(Resource, Default)]
pub struct Host {
    clients: BTreeMap<ClientId, ClientState>,
    /// What we've told everyone else about [Self::players].
    announced_players: Players,
}

#[derive(Debug, PartialEq)]
enum ClientState {
    /// We are still waiting for its first message.
    Unknown,
    /// Has another version than we do, and is going to leave on its own.
    Refused,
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

impl Host {
    /// Lets others join the current universe. It's up to the caller to exchange packets with them.
    pub fn start(world: &mut World) {
        world.insert_resource(Self::default());
        world.insert_resource(RenetServer::new(connection_config()));
    }

    pub(crate) fn players(&self, current_tick: u32) -> Players {
        let mut result = Players::ONLY_HOST;
        for client in self.clients.values() {
            let is_ready = match client {
                ClientState::Unknown | ClientState::Refused => continue,
                ClientState::NeedsUniverse | ClientState::LoadsUniverse => false,
                ClientState::Plays {
                    last_completed_tick,
                    ..
                } => current_tick.saturating_sub(*last_completed_tick) <= MAX_DELAY_IN_TICKS,
            };
            result.total += 1;
            result.waiting_for += u32::from(!is_ready);
        }
        result
    }

    /// Everyone who either has our universe, or will have it once all messages before this one have arrived.
    fn with_universe(&self) -> impl Iterator<Item = ClientId> {
        let clients = self.clients.iter();
        clients
            .filter(|(_, state)| {
                matches!(
                    state,
                    ClientState::LoadsUniverse | ClientState::Plays { .. }
                )
            })
            .map(|(id, _)| *id)
    }
}

fn update_clients(event: On<RenetServerEvent>, mut host: ResMut<Host>) {
    match &event.0 {
        ServerEvent::ClientConnected { client_id } => {
            info!("Client {client_id} has connected");
            host.clients.insert(*client_id, ClientState::Unknown);
        }
        ServerEvent::ClientDisconnected { client_id, reason } => {
            info!("Client {client_id} has disconnected: {reason}");
            host.clients.remove(client_id);
        }
    }
}

fn receive_messages(
    mut host: ResMut<Host>,
    mut server: ResMut<RenetServer>,
    version: Res<GameVersion>,
    faction: Res<LocalPlayerFaction>,
    time: Res<SimulationTime>,
    mut commands: MessageWriter<IssuedPlayerCommand>,
) {
    for (id, state) in &mut host.clients {
        while let Some(message) = receive_from_client(&mut server, *id) {
            if *state == ClientState::Unknown {
                *state = welcome(&mut server, *id, &version, message);
                continue;
            }
            match message {
                Ok(ToHost::Hello(_)) => {}
                Ok(ToHost::UniverseLoaded) => {
                    if *state == ClientState::LoadsUniverse {
                        *state = ClientState::Plays {
                            last_completed_tick: time.tick(),
                            new_commands: 0,
                        };
                    }
                }
                Ok(ToHost::TickCompleted(tick)) => {
                    if let ClientState::Plays {
                        last_completed_tick,
                        ..
                    } = state
                    {
                        *last_completed_tick = tick;
                    }
                }
                Ok(ToHost::Command(command)) => {
                    // Everything else was meant for a universe that has just been replaced
                    if let ClientState::Plays { new_commands, .. } = state {
                        *new_commands += 1;
                        // Everyone shares the same faction for now
                        commands.write(IssuedPlayerCommand {
                            faction: faction.faction_id,
                            command,
                        });
                    }
                }
                Ok(ToHost::OutOfSync) => {
                    if matches!(state, ClientState::Plays { .. }) {
                        warn!("Client {id} has a different universe, and gets a new copy");
                        *state = ClientState::NeedsUniverse;
                    }
                }
                Err(error) => {
                    error!("Disconnecting client {id}, unable to read its message: {error}");
                    server.disconnect(*id);
                    break;
                }
            }
        }
    }
}

/// Decides what happens after the first message of a client.
fn welcome(
    server: &mut RenetServer,
    client: ClientId,
    version: &GameVersion,
    message: Result<ToHost, String>,
) -> ClientState {
    let problem = match message {
        Ok(ToHost::Hello(theirs)) => version.find_problem(&theirs),
        _ => Some(format!(
            "The host uses version {} of the game, and you have a different one.",
            version.name
        )),
    };
    let Some(problem) = problem else {
        return ClientState::NeedsUniverse;
    };
    info!("Client {client} isn't able to join: {problem}");
    // It'd never get this message if we were the ones who end the connection
    send_to_clients(server, [client], &ToClient::Refused(problem));
    ClientState::Refused
}

/// Everything stands still until they have caught up.
fn wait_for_clients(
    host: Res<Host>,
    simulation_time: Res<SimulationTime>,
    mut virtual_time: ResMut<Time<Virtual>>,
    fixed_time: Res<Time<Fixed>>,
) {
    if host.players(simulation_time.tick()).waiting_for > 0 {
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
    for (id, state) in &mut host.clients {
        if let ClientState::Plays { new_commands, .. } = state
            && *new_commands > 0
        {
            let message = ToClient::OwnCommands(std::mem::take(new_commands));
            send_to_clients(&mut server, [*id], &message);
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

fn broadcast_pause<const IS_PAUSED: bool>(host: Res<Host>, mut server: ResMut<RenetServer>) {
    let message = ToClient::SetPaused(IS_PAUSED);
    send_to_clients(&mut server, host.with_universe(), &message);
}

/// Sends a copy to everyone who doesn't have our universe yet. We continue with the original as soon as they are ready.
fn send_universe(world: &mut World) {
    world.resource_scope(|world, mut host: Mut<Host>| {
        let clients: Vec<_> = host
            .clients
            .iter_mut()
            .filter(|(_, state)| **state == ClientState::NeedsUniverse)
            .map(|(id, state)| {
                *state = ClientState::LoadsUniverse;
                *id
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

fn broadcast_players(
    mut host: ResMut<Host>,
    mut server: ResMut<RenetServer>,
    time: Res<SimulationTime>,
) {
    let players = host.players(time.tick());
    if host.announced_players != players {
        host.announced_players = players;
        let message = ToClient::Players(players);
        send_to_clients(&mut server, host.with_universe(), &message);
    }
}

/// We are about to load something else.
fn request_new_universe(mut host: ResMut<Host>) {
    for state in host.clients.values_mut() {
        if matches!(
            state,
            ClientState::LoadsUniverse | ClientState::Plays { .. }
        ) {
            *state = ClientState::NeedsUniverse;
        }
    }
}
