use crate::task_cancellation::{
    AbortTasksRequest, TaskCancellationWhileActiveRequest, TaskCancellationWhileInQueueRequest,
};
use crate::utility::stop_idle_ships;
use crate::{behaviors, ship_destruction, task_cancellation, task_lifecycle};
use bevy::app::App;
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, Plugin};
use common::events::DestroyShipMessage;
use common::events::send_signal_event::SendSignalEvent;
use common::system_sets::{SimulationSystems, SimulationSystemsPlugin};
use pathfinding::DistancesPlugin;

pub struct ShipAiPlugin;
impl Plugin for ShipAiPlugin {
    fn build(&self, app: &mut App) {
        SimulationSystemsPlugin::ensure_is_added(app);
        app.add_plugins(DistancesPlugin);

        app.add_message::<SendSignalEvent>();
        app.add_message::<DestroyShipMessage>();
        app.add_message::<AbortTasksRequest>();
        app.add_message::<TaskCancellationWhileActiveRequest>();
        app.add_message::<TaskCancellationWhileInQueueRequest>();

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
                    task_cancellation::handle_abort_requests,
                    task_cancellation::handle_task_cancellation_while_in_queue_requests,
                    task_cancellation::handle_task_cancellation_while_active_requests,
                    ship_destruction::cancel_tasks_of_destroyed_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::TaskCancellationRequests),
                ship_destruction::despawn_destroyed_ships
                    .in_set(SimulationSystems::ShipDestruction),
            ),
        );
    }
}
