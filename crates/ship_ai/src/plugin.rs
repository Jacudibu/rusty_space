use crate::task_cancellation::{AbortTasksCommand, CancelTaskCommand};
use crate::utility::stop_idle_ships;
use crate::waypoints::ChangeWaypointCommand;
use crate::{behaviors, ship_destruction, task_cancellation, task_lifecycle};
use bevy::app::App;
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, Plugin};
use common::commands::DestroyShipCommand;
use common::commands::SendSignalCommand;
use common::system_sets::{SimulationSystems, SimulationSystemsPlugin};
use navigation::DistancesPlugin;

pub struct ShipAiPlugin;
impl Plugin for ShipAiPlugin {
    fn build(&self, app: &mut App) {
        SimulationSystemsPlugin::ensure_is_added(app);
        app.add_plugins(DistancesPlugin);

        app.add_message::<SendSignalCommand>();
        app.add_message::<DestroyShipCommand>();
        app.add_message::<AbortTasksCommand>();
        app.add_message::<CancelTaskCommand>();
        app.add_message::<ChangeWaypointCommand>();

        task_lifecycle::register_all_tasks(app);

        app.add_systems(
            FixedUpdate,
            (
                (
                    behaviors::auto_construct::handle_idle_ships,
                    behaviors::auto_trade::handle_idle_ships,
                    behaviors::auto_harvest::handle_idle_ships,
                    behaviors::auto_mine::handle_idle_ships,
                    stop_idle_ships::stop_idle_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::Behaviors),
                (
                    task_cancellation::abort_tasks,
                    task_cancellation::cancel_requested_tasks,
                    ship_destruction::cancel_tasks_of_destroyed_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::TaskCancellationCommands),
                ship_destruction::despawn_destroyed_ships
                    .in_set(SimulationSystems::ShipDestruction),
            ),
        );
    }
}
