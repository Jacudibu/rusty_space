//! The common entry point for everything players can do to the universe.

mod command;
mod construction_site_position;
mod execution;
mod module_requirements;
mod possible_orders;
mod requested_task;

use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::prelude::{IntoScheduleConfigs, Messages, OnExit, ResMut, in_state, on_message};
use common::states::ApplicationState;
use common::system_sets::{SimulationSystems, SimulationSystemsPlugin};

pub use command::{
    CommandOutbox, IssuedPlayerCommand, PlayerCommand, PlayerCommandWriter, Waypoint,
};
pub use construction_site_position::{
    ConstructionSitePositionError, ConstructionSitePositions, Obstacle,
};
pub use module_requirements::ModuleRequirements;
pub use possible_orders::{PossibleExchange, PossibleOrders};
pub use requested_task::RequestedTask;

/// Executes all [PlayerCommand]s.
pub struct PlayerCommandsPlugin;
impl Plugin for PlayerCommandsPlugin {
    fn build(&self, app: &mut App) {
        SimulationSystemsPlugin::ensure_is_added(app);
        app.add_message::<IssuedPlayerCommand>();

        app.add_systems(
            FixedUpdate,
            (
                execution::execute_commands,
                execution::place_construction_sites,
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
        app.add_systems(OnExit(ApplicationState::InGame), forget_commands);
    }
}

/// These were meant for a universe that doesn't exist anymore.
fn forget_commands(
    mut messages: ResMut<Messages<IssuedPlayerCommand>>,
    outbox: Option<ResMut<CommandOutbox>>,
) {
    messages.clear();
    if let Some(mut outbox) = outbox {
        outbox.0.clear();
    }
}
