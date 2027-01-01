use crate::states::SimulationState;
use bevy::app::{App, FixedUpdate, Plugin};
use bevy::prelude::{IntoScheduleConfigs, SystemSet, in_state};

/// The individual steps of a single simulation tick, all of which are part of the [FixedUpdate] schedule.
///
/// They are always executed in the order in which they are defined here, no matter which crate they come from.
/// Anything that influences the simulation should be part of one of these sets, as the outcome of a tick would
/// otherwise depend on thread timings.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimulationSystems {
    /// Players tell their ships and stations what to do.
    PlayerCommands,
    /// Construction sites consume materials and progress. Might complete tasks.
    Construction,
    /// Ships work on their active task.
    TaskUpdate,
    /// Completed tasks are wrapped up and replaced by the next task in the queue.
    TaskCompletion,
    /// Guns fire, and whoever has no hull points left is about to be destroyed.
    Combat,
    /// Stations react to everything which changed their inventories.
    Production,
    /// Asteroids are despawned and respawned.
    Asteroids,
    /// Idle ships decide what they want to do next.
    Behaviors,
    /// Commands to cancel tasks remove them from their queues.
    TaskCancellationCommands,
    /// New tasks are added to the queues.
    TaskCreation,
    /// Cleanup for all tasks which have been cancelled or interrupted.
    TaskCancellation,
    /// Destroyed ships are removed. All of their tasks have already been cancelled at this point.
    ShipDestruction,
    /// Destroyed stations are removed. The ships inside of them are free to go.
    StationDestruction,
    /// Whatever has been dropped ends up inside of cargo crates, and empty ones disappear.
    CargoCrates,
    /// Initialization for all tasks which will be updated for the first time during the next tick.
    TaskStart,
}

/// Configures the order in which [SimulationSystems] are executed.
pub struct SimulationSystemsPlugin;
impl SimulationSystemsPlugin {
    /// Adds this plugin in case it hasn't been added by another crate yet.
    pub fn ensure_is_added(app: &mut App) {
        if !app.is_plugin_added::<Self>() {
            app.add_plugins(Self);
        }
    }
}

impl Plugin for SimulationSystemsPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            FixedUpdate,
            (
                SimulationSystems::PlayerCommands,
                SimulationSystems::Construction,
                SimulationSystems::TaskUpdate,
                SimulationSystems::TaskCompletion,
                SimulationSystems::Combat,
                SimulationSystems::Production,
                SimulationSystems::Asteroids,
                SimulationSystems::Behaviors,
                SimulationSystems::TaskCancellationCommands,
                SimulationSystems::TaskCreation,
                SimulationSystems::TaskCancellation,
                SimulationSystems::ShipDestruction,
                SimulationSystems::StationDestruction,
                SimulationSystems::CargoCrates,
                SimulationSystems::TaskStart,
            )
                .chain()
                .run_if(in_state(SimulationState::Running)),
        );
    }
}
