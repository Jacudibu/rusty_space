use crate::roles::ChangeRoleCommand;
use crate::task_cancellation::{AbortTasksCommand, CancelTaskCommand};
use crate::utility::stop_idle_ships;
use crate::waypoints::ChangeWaypointCommand;
use crate::{behaviors, roles, ship_destruction, task_cancellation, task_lifecycle};
use bevy::app::App;
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, Plugin, on_message};
use common::commands::DestroyShipCommand;
use common::commands::SendSignalCommand;
use common::events::{GateWasOpenedEvent, ShipWasBuiltEvent};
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
        app.add_message::<ChangeRoleCommand>();
        app.add_message::<ShipWasBuiltEvent>();
        app.add_message::<GateWasOpenedEvent>();

        task_lifecycle::register_all_tasks(app);

        app.add_systems(
            FixedUpdate,
            (
                (
                    // Their new behavior needs to be in place before any of the old ones come up with something else to do.
                    roles::choose_roles_of_new_ships.run_if(on_message::<ShipWasBuiltEvent>),
                    roles::change_roles.run_if(on_message::<ChangeRoleCommand>),
                    behaviors::auto_construct::handle_idle_ships,
                    // They have less to choose from than all other traders, so they go first.
                    behaviors::assigned_trade::handle_idle_ships,
                    behaviors::auto_trade::handle_idle_ships,
                    behaviors::auto_harvest::handle_idle_ships,
                    behaviors::auto_mine::handle_idle_ships,
                    behaviors::leave_opened_gates::leave_opened_gates
                        .run_if(on_message::<GateWasOpenedEvent>),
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
