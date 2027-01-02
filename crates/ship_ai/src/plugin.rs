use crate::retreats::ResupplyFleetCommand;
use crate::roles::ChangeRoleCommand;
use crate::task_cancellation::{AbortTasksCommand, CancelTaskCommand};
use crate::utility::{stop_idle_ships, tractor_beams};
use crate::waypoints::ChangeWaypointCommand;
use crate::{
    behaviors, fleet_replacements, fleets, invasions, jettison, retreats, roles, ship_destruction,
    task_cancellation, task_lifecycle,
};
use bevy::app::App;
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, Plugin, in_state, on_message};
use common::commands::{
    DestroyShipCommand, JettisonCargoCommand, LaunchInvasionCommand, SendSignalCommand,
};
use common::events::{
    CargoWasDroppedEvent, ShipBecameAWreckEvent, ShipIsInTroubleEvent, ShipWasBuiltEvent,
};
use common::states::SimulationState;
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
        app.add_message::<ResupplyFleetCommand>();
        app.add_message::<ShipIsInTroubleEvent>();
        app.add_message::<ShipWasBuiltEvent>();
        app.add_message::<JettisonCargoCommand>();
        app.add_message::<LaunchInvasionCommand>();
        app.add_message::<CargoWasDroppedEvent>();
        app.add_message::<ShipBecameAWreckEvent>();

        task_lifecycle::register_all_tasks(app);

        app.add_systems(
            FixedUpdate,
            (
                // The slowest engine sets the limit, and bonuses aren't saved
                (tractor_beams::adjust_engines, fleets::limit_speed)
                    .chain()
                    .after(SimulationSystems::Construction)
                    .before(SimulationSystems::TaskUpdate)
                    .run_if(in_state(SimulationState::Running)),
                (
                    // Nobody who retreats does anything else in the meantime
                    retreats::start_retreats.run_if(on_message::<ShipIsInTroubleEvent>),
                    retreats::resupply_fleets.run_if(on_message::<ResupplyFleetCommand>),
                    retreats::handle_idle_ships,
                    fleet_replacements::turn_around,
                    fleet_replacements::assign_replacements
                        .run_if(fleet_replacements::is_time_to_update),
                    // Their new behavior needs to be in place before any of the old ones come up with something else to do.
                    roles::choose_roles_of_new_ships.run_if(on_message::<ShipWasBuiltEvent>),
                    invasions::launch_invasions.run_if(on_message::<LaunchInvasionCommand>),
                    roles::change_roles.run_if(on_message::<ChangeRoleCommand>),
                    invasions::direct_fleets.run_if(fleet_replacements::is_time_to_update),
                    // Nobody gets any tasks from a fleet they've just left. If the fleet is gone, they change their role a tick later.
                    fleets::command_fleets,
                    behaviors::auto_construct::handle_idle_ships,
                    behaviors::auto_recycle::handle_idle_ships,
                    // They have less to choose from than all other traders, so they go first.
                    behaviors::assigned_trade::handle_idle_ships,
                    behaviors::auto_trade::handle_idle_ships,
                    behaviors::auto_harvest::handle_idle_ships,
                    behaviors::auto_mine::handle_idle_ships,
                    behaviors::guard::handle_idle_ships,
                    stop_idle_ships::stop_idle_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::Behaviors),
                (
                    task_cancellation::abort_tasks,
                    task_cancellation::cancel_requested_tasks,
                    jettison::cancel_tasks,
                    ship_destruction::cancel_tasks_of_destroyed_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::TaskCancellationCommands),
                (
                    jettison::jettison_cargo,
                    // All the tasks are final for this tick, and destroyed ships still have to let go
                    tractor_beams::release_wrecks,
                    ship_destruction::despawn_destroyed_ships,
                )
                    .chain()
                    .in_set(SimulationSystems::ShipDestruction),
            ),
        );
    }
}
