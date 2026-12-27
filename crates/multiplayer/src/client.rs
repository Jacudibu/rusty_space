use crate::checksum::UniverseChecksum;
use crate::connection;
use crate::player_name::PlayerName;
use crate::protocol::{
    TickData, ToClient, ToHost, connection_config, decompress_universe, receive_from_host,
    send_to_host,
};
use crate::status::{MultiplayerStatus, Players};
use crate::tick_limit::limit_ticks;
use crate::version::GameVersion;
use bevy::app::{
    App, FixedLast, FixedUpdate, Plugin, PreUpdate, RunFixedMainLoop, RunFixedMainLoopSystems,
};
use bevy::asset::io::file::FileAssetReader;
use bevy::log::{error, info};
use bevy::prelude::{
    Fixed, IntoScheduleConfigs, MessageWriter, Mut, OnEnter, Res, ResMut, Resource, Time, Virtual,
    World, in_state, resource_exists,
};
use bevy::tasks::IoTaskPool;
use bevy_renet::{RenetClient, RenetReceive};
use common::components::LocalPlayerFaction;
use common::constants::BevyResult;
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, SimulationState};
use common::system_sets::SimulationSystems;
use persistence::data::UniverseSaveData;
use persistence::save_file;
use player_commands::{CommandOutbox, IssuedPlayerCommand, PendingCommands, PlayerCommand};
use save_games::{create_snapshot, load_universe};
use std::collections::VecDeque;
use std::path::PathBuf;

/// Ticks never arrive at exactly the same pace, so it's fine if there are a few in reserve.
/// Whenever there are more than that, we try to catch up.
const TICKS_IN_RESERVE: usize = 2;

/// For every additional tick. That's 10 %, so nobody should notice if it's just a few of them.
const SPEED_PER_ADDITIONAL_TICK: f64 = 0.1;
const MAX_SPEED: f64 = 10.0;

pub(crate) struct ClientPlugin;
impl Plugin for ClientPlugin {
    fn build(&self, app: &mut App) {
        let is_client = resource_exists::<Client>;
        app.init_resource::<OutOfSyncDirectory>()
            .add_systems(
                PreUpdate,
                receive_messages.after(RenetReceive).run_if(is_client),
            )
            .add_systems(
                RunFixedMainLoop,
                (send_commands, follow_host)
                    .chain()
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                    .run_if(is_client)
                    .run_if(ApplicationState::is_not_loading),
            )
            .add_systems(
                FixedUpdate,
                start_tick
                    .before(SimulationSystems::PlayerCommands)
                    .run_if(is_client)
                    .run_if(in_state(SimulationState::Running)),
            )
            .add_systems(
                FixedLast,
                complete_tick
                    .run_if(is_client)
                    .run_if(in_state(SimulationState::Running)),
            )
            .add_systems(
                OnEnter(ApplicationState::InGame),
                finish_loading.run_if(is_client),
            );
    }
}

/// Exists for as long as we are part of a universe that belongs to somebody else, starting with the attempt to join it.
#[derive(Resource, Default)]
pub struct Client {
    phase: Phase,
    /// All parts of the universe which have arrived so far.
    downloaded: Vec<u8>,
    /// Goes up to 1.0. Only exists while we are downloading something.
    download_progress: Option<f32>,
    /// Everything that has already happened at the host, but not in here.
    next_steps: VecDeque<Step>,
    /// We've noticed that something is different, and are waiting for a new copy of the universe.
    is_out_of_sync: bool,
    /// How many of our own commands are going to be executed in the next tick we receive.
    own_commands: u32,
    /// What the host has told us about them.
    players: Option<Players>,
    /// Something the player should know about once we've left.
    problem: Option<String>,
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Phase {
    /// We are still in our own universe, which stands still until then, or in the main menu.
    #[default]
    WaitsForUniverse,
    LoadsUniverse,
    Plays,
}

enum Step {
    LoadUniverse(Box<UniverseSaveData>),
    SetPaused(bool),
    Tick {
        data: TickData,
        /// How many of its commands are our own ones.
        own_commands: u32,
    },
}

/// Whenever our universe is different from the one of the host, both of them end up in here, so we can find out why.
///
/// These are regular save files. They already contain whatever happened after somebody noticed, which is about a second.
#[derive(Resource)]
pub struct OutOfSyncDirectory(pub PathBuf);

impl Default for OutOfSyncDirectory {
    fn default() -> Self {
        Self(FileAssetReader::get_base_path().join("saves/out_of_sync"))
    }
}

impl Client {
    /// Replaces our universe with the one of the host. It's up to the caller to exchange packets with them.
    pub fn start(world: &mut World) {
        world.insert_resource(Self::default());
        world.insert_resource(CommandOutbox::default());
        let mut connection = RenetClient::new(connection_config());
        let version = world.resource::<GameVersion>().clone();
        send_to_host(&mut connection, &ToHost::Hello(version));
        let name = world.resource::<PlayerName>().0.clone();
        send_to_host(&mut connection, &ToHost::Join { name });
        world.insert_resource(connection);
    }

    /// Doesn't return anything if we haven't heard anything from the host yet.
    pub(crate) fn status(&self) -> Option<MultiplayerStatus> {
        if let Some(progress) = self.download_progress {
            return Some(MultiplayerStatus::Downloading { progress });
        }
        let players = self.players.clone()?;
        Some(MultiplayerStatus::Playing { players })
    }

    /// We are on our own again. If it's still the universe of the host, players get some time to notice that.
    pub(crate) fn stop(world: &mut World) {
        let Some(client) = world.remove_resource::<Self>() else {
            return;
        };
        let reason = connection::close(world);
        world.insert_resource(MultiplayerStatus::Offline(client.problem.or(reason)));
        world.remove_resource::<CommandOutbox>();
        // The host is the only one who'd have executed these
        world.resource_mut::<PendingCommands>().clear();
        let mut time = world.resource_mut::<Time<Virtual>>();
        time.set_relative_speed(1.0);
        if client.phase != Phase::WaitsForUniverse {
            set_paused(world, true);
        }
    }

    fn receive(&mut self, message: ToClient) -> Result<(), String> {
        match message {
            ToClient::Refused(reason) => return Err(reason),
            ToClient::Players(players) => self.players = Some(players),
            ToClient::UniversePart {
                data,
                remaining_bytes,
            } => {
                self.downloaded.extend(data);
                let bytes = self.downloaded.len() as f32;
                self.download_progress = Some(bytes / (bytes + remaining_bytes as f32));
                if remaining_bytes == 0 {
                    self.download_progress = None;
                    let compressed = std::mem::take(&mut self.downloaded);
                    let universe = decompress_universe(&compressed).map_err(describe_nonsense)?;
                    // Nobody needs to know how we'd have gotten there, unless we want to compare both of them
                    if !self.is_out_of_sync {
                        self.next_steps.clear();
                    }
                    let universe = Box::new(universe);
                    self.next_steps.push_back(Step::LoadUniverse(universe));
                }
            }
            ToClient::OwnCommands(amount) => self.own_commands = amount,
            ToClient::Tick(data) => self.next_steps.push_back(Step::Tick {
                data,
                own_commands: std::mem::take(&mut self.own_commands),
            }),
            ToClient::SetPaused(is_paused) => {
                self.next_steps.push_back(Step::SetPaused(is_paused));
            }
        }
        Ok(())
    }

    /// The amount of ticks until something else has to happen.
    fn available_ticks(&self) -> usize {
        let steps = self.next_steps.iter();
        steps.take_while(|x| matches!(x, Step::Tick { .. })).count()
    }

    fn load_universe(&mut self, world: &mut World, universe: UniverseSaveData) {
        if std::mem::take(&mut self.is_out_of_sync) {
            let ours = create_snapshot(world);
            let directory = world.resource::<OutOfSyncDirectory>().0.clone();
            write_in_background(directory, [("client", ours), ("host", universe.clone())]);
        }
        self.phase = Phase::LoadsUniverse;
        load_universe(world, universe);
    }
}

fn write_in_background(directory: PathBuf, files: [(&'static str, UniverseSaveData); 2]) {
    let write = async move {
        for (name, data) in files {
            let path = directory.join(name).with_extension("ron");
            match save_file::write_readable(&path, &data) {
                Ok(()) => info!("Created {}", path.display()),
                Err(error) => error!("Unable to create {}: {error}", path.display()),
            }
        }
    };
    IoTaskPool::get().spawn(write).detach();
}

fn set_paused(world: &mut World, is_paused: bool) {
    // There's nothing to pause within the main menu
    let faction = world.get_resource::<LocalPlayerFaction>();
    let Some(faction) = faction.map(|x| x.faction_id) else {
        return;
    };
    world.write_message(IssuedPlayerCommand {
        faction,
        command: PlayerCommand::SetPaused(is_paused),
    });
}

fn receive_messages(mut client: ResMut<Client>, mut connection: ResMut<RenetClient>) {
    while let Some(message) = receive_from_host(&mut connection) {
        let result = message.map_err(describe_nonsense);
        if let Err(problem) = result.and_then(|x| client.receive(x)) {
            client.problem = Some(problem);
            connection.disconnect();
            break;
        }
    }
}

fn describe_nonsense(error: String) -> String {
    error!("Unable to read a message of the host: {error}");
    "Unable to understand what the host is telling us.".into()
}

/// The host sends them back to us once they are part of a tick, and that's when they are executed.
fn send_commands(mut outbox: ResMut<CommandOutbox>, mut connection: ResMut<RenetClient>) {
    for command in outbox.0.drain(..) {
        send_to_host(&mut connection, &ToHost::Command(command));
    }
}

/// Does whatever the host has already done. Ticks aren't started in here, this just decides how many of them we are ready for.
fn follow_host(world: &mut World) {
    if world.resource::<RenetClient>().is_disconnected() {
        Client::stop(world);
        limit_ticks_in_world(world, 0);
        return;
    }

    let ticks = world.resource_scope(|world, mut client: Mut<Client>| {
        let ticks = client.available_ticks();
        if ticks == 0 {
            // These only take effect with the next frame, so there can't be more than one of them at once
            match client.next_steps.pop_front() {
                Some(Step::LoadUniverse(universe)) => client.load_universe(world, *universe),
                Some(Step::SetPaused(is_paused)) => set_paused(world, is_paused),
                Some(Step::Tick { .. }) | None => {}
            }
        }
        ticks
    });

    let mut time = world.resource_mut::<Time<Virtual>>();
    time.set_relative_speed_f64(catch_up_speed(ticks));
    limit_ticks_in_world(world, ticks as u32);
}

fn limit_ticks_in_world(world: &mut World, ticks: u32) {
    world.resource_scope(|world, mut virtual_time: Mut<Time<Virtual>>| {
        limit_ticks(ticks, &mut virtual_time, world.resource::<Time<Fixed>>());
    });
}

fn catch_up_speed(available_ticks: usize) -> f64 {
    let additional_ticks = available_ticks.saturating_sub(TICKS_IN_RESERVE);
    (1.0 + additional_ticks as f64 * SPEED_PER_ADDITIONAL_TICK).min(MAX_SPEED)
}

/// Nothing has happened yet, so this is the right moment to compare our universe with the one of the host.
fn start_tick(
    mut client: ResMut<Client>,
    mut connection: ResMut<RenetClient>,
    mut commands: MessageWriter<IssuedPlayerCommand>,
    mut pending_commands: ResMut<PendingCommands>,
    checksum: UniverseChecksum,
    time: Res<SimulationTime>,
) -> BevyResult {
    let Some(Step::Tick { data, own_commands }) = client.next_steps.pop_front() else {
        return Err("There shouldn't be any ticks without the permission of the host".into());
    };

    let expected = data.checksum.filter(|_| !client.is_out_of_sync);
    if expected.is_some_and(|x| x != checksum.calculate()) {
        error!(
            "Our universe is different from the one of the host in tick {}!",
            time.tick()
        );
        client.is_out_of_sync = true;
        send_to_host(&mut connection, &ToHost::OutOfSync);
    }

    commands.write_batch(data.commands);
    pending_commands.mark_as_executed(own_commands.into());
    Ok(())
}

fn complete_tick(mut connection: ResMut<RenetClient>, time: Res<SimulationTime>) {
    send_to_host(&mut connection, &ToHost::TickCompleted(time.tick()));
}

fn finish_loading(mut client: ResMut<Client>, mut connection: ResMut<RenetClient>) {
    if client.phase == Phase::LoadsUniverse {
        client.phase = Phase::Plays;
        send_to_host(&mut connection, &ToHost::UniverseLoaded);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::nothing_to_do(0, 1.0)]
    #[case::enough_in_reserve(2, 1.0)]
    #[case::slightly_behind(3, 1.1)]
    #[case::far_behind(1000, 10.0)]
    fn clients_catch_up(#[case] available_ticks: usize, #[case] expected: f64) {
        assert_eq!(expected, catch_up_speed(available_ticks));
    }
}
