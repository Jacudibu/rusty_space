//! The common entry point for everything players can do to the universe.

mod command;
mod construction_site_position;
mod evil_gates;
mod execution;
mod free_planets;
mod module_requirements;
mod possible_orders;
mod requested_task;

use bevy::app::{App, FixedFirst, FixedUpdate, Plugin, Update};
use bevy::prelude::{
    IntoScheduleConfigs, Messages, OnExit, ResMut, in_state, not, on_message, resource_exists,
};
use common::events::StationWasPlacedEvent;
use common::states::{ApplicationState, SimulationState};
use common::system_sets::{SimulationSystems, SimulationSystemsPlugin};

pub use command::{
    CommandOutbox, IssuedPlayerCommand, PendingCommands, PlayerCommand, PlayerCommandWriter,
    SentCommand, Waypoint,
};
pub use construction_site_position::{
    ConstructionSitePositionError, ConstructionSitePositions, Obstacle,
};
pub use free_planets::{FoundingError, FreePlanets};
pub use module_requirements::ModuleRequirements;
pub use possible_orders::{ExchangePartner, PossibleExchange, PossibleOrders};
pub use requested_task::RequestedTask;

/// Everything that's required to send a [PlayerCommand]. Without [PlayerCommandsPlugin], they don't have any effect,
/// which is useful to test whoever sends them.
pub struct CommandQueuePlugin;
impl Plugin for CommandQueuePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<IssuedPlayerCommand>()
            .add_message::<StationWasPlacedEvent>()
            .init_resource::<PendingCommands>()
            .add_systems(
                // Everything that has been sent before a tick is a part of it. The simulation doesn't care about this.
                FixedFirst,
                clear_pending_commands
                    .run_if(in_state(SimulationState::Running))
                    .run_if(not(resource_exists::<CommandOutbox>)),
            )
            .add_systems(OnExit(ApplicationState::InGame), forget_commands);
    }
}

/// Executes all [PlayerCommand]s.
pub struct PlayerCommandsPlugin;
impl Plugin for PlayerCommandsPlugin {
    fn build(&self, app: &mut App) {
        SimulationSystemsPlugin::ensure_is_added(app);
        app.add_plugins(CommandQueuePlugin);

        app.add_systems(
            FixedUpdate,
            (
                execution::execute_commands,
                execution::place_stations,
                execution::found_colonies,
                evil_gates::place_evil_gates,
                evil_gates::change_evil_gates,
            )
                .chain()
                .in_set(SimulationSystems::PlayerCommands)
                .run_if(on_message::<IssuedPlayerCommand>),
        );
        app.add_systems(
            Update,
            execution::set_paused
                .run_if(in_state(ApplicationState::InGame))
                .run_if(on_message::<IssuedPlayerCommand>),
        );
    }
}

fn clear_pending_commands(mut pending: ResMut<PendingCommands>) {
    pending.clear();
}

/// These were meant for a universe that doesn't exist anymore.
fn forget_commands(
    mut messages: ResMut<Messages<IssuedPlayerCommand>>,
    outbox: Option<ResMut<CommandOutbox>>,
    mut placed_stations: ResMut<Messages<StationWasPlacedEvent>>,
    mut pending: ResMut<PendingCommands>,
) {
    messages.clear();
    placed_stations.clear();
    pending.clear();
    if let Some(mut outbox) = outbox {
        outbox.0.clear();
    }
}
