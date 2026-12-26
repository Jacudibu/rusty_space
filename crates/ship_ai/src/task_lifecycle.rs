use crate::task_cancellation::AbortTasksCommand;
use crate::task_creation::{self, PlanAgainCommand, TaskCreationErrorReason, TaskCreationParams};
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::apply_next_task;
use crate::utility::task_result::TaskResult;
use crate::waypoints::{self, ChangeWaypointCommand};
use bevy::app::App;
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
use bevy::prelude::{
    BevyError, Commands, FixedUpdate, IntoScheduleConfigs, MessageReader, MessageWriter, Query,
    on_message, warn,
};
use common::commands::InsertTaskIntoQueueCommand;
use common::components::Ship;
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::constants::BevyResult;
use common::events::task_events::{
    AllTaskStartedMessageWriters, CancelledTaskState, TaskCancelledEvent, TaskCompletedEvent,
    TaskStartedEvent,
};
use common::impl_all_task_kinds;
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::*;
use std::any::type_name;

/// Implementing this is all that's necessary to define how a task behaves.
///
/// Everything that is the same for all tasks - adding and removing the [ShipTask] component, advancing the
/// [TaskQueue] and sending events - is already taken care of by the generic systems below.
/// That's why there's no need to do any of this within implementations of this trait.
///
/// Each step may request custom parameters. Just set these to `()` if they aren't needed.
pub(crate) trait TaskLifecycle: ShipTaskData + Into<TaskKind> {
    /// The parameters used by [Self::on_started].
    type StartParams: SystemParam + 'static;
    /// The parameters used by [Self::update].
    type UpdateParams: SystemParam + 'static;
    /// The parameters used by [Self::on_completed].
    type CompletionParams: SystemParam + 'static;
    /// The parameters used by [Self::on_cancelled].
    type CancellationParams: SystemParam + 'static;

    /// Whether this task may be cancelled or interrupted while it is actively being executed.
    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = false;

    /// Checks whether a ship is able to do this, and returns where it has to go for that.
    ///
    /// Needs to be implemented for all tasks which can be requested through an [InsertTaskIntoQueueCommand].
    /// Players get to know the result before they send any commands, so this shouldn't depend on what the ship is doing right now.
    fn check(
        &self,
        _ship: ShipEntity,
        _requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        Err(TaskCreationErrorReason::CreationOfThisTaskIsNotSupported)
    }

    /// Fills the `plan` with all subtasks necessary to achieve this task. Only called if [Self::check] was successful.
    ///
    /// Needs to be implemented for all tasks which can be requested through an [InsertTaskIntoQueueCommand].
    /// Nothing should be changed if this returns an error, as the plan won't be executed.
    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        Err(plan.error(TaskCreationErrorReason::CreationOfThisTaskIsNotSupported))
    }

    /// Called once after the task has become active, before it is updated for the first time.
    /// All tasks of the ship will be cancelled if this returns an error.
    fn on_started(
        _ship: ShipEntity,
        _task: &mut Self,
        _params: &mut SystemParamItem<Self::StartParams>,
    ) -> BevyResult {
        Ok(())
    }

    /// Called once every tick to update **all** ships with this task.
    ///
    /// # Returns
    /// The result for all ships, in any order. [TaskResult::Ongoing] may be omitted.
    fn update(params: SystemParamItem<Self::UpdateParams>) -> Vec<(ShipEntity, TaskResult)>;

    /// Called after the task has been completed.
    ///
    /// All tasks of the ship will be cancelled if this returns an error, which includes a call to [Self::on_cancelled]
    /// for this task. That's why nothing should be changed before it's clear that there won't be an error.
    fn on_completed(
        _ship: ShipEntity,
        _task: &Self,
        _params: &mut SystemParamItem<Self::CompletionParams>,
    ) -> BevyResult {
        Ok(())
    }

    /// Called after the task has been cancelled. Needs to revert everything which has already been done during the previous steps.
    fn on_cancelled(
        _ship: ShipEntity,
        _task: &Self,
        _state: CancelledTaskState,
        _params: &mut SystemParamItem<Self::CancellationParams>,
    ) -> BevyResult {
        Ok(())
    }

    /// The tasks which are necessary to continue after this has been interrupted.
    /// The ship will still be in the same sector, but might be somewhere else within it.
    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![self.into()]
    }

    /// The position a ship needs to fly to in order to execute this task, if there is any.
    fn target_position(&self, _positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        None
    }
}

/// Registers all events and systems for every existing task.
pub(crate) fn register_all_tasks(app: &mut App) {
    app.add_message::<InsertTaskIntoQueueCommand>();
    app.add_message::<PlanAgainCommand>();

    macro_rules! register_all_tasks {
        ($(($variant:ident, $snake_case_variant:ident)),*) => {
            $(
                app.add_message::<TaskStartedEvent<$variant>>();
                app.add_message::<TaskCompletedEvent<$variant>>();
                app.add_message::<TaskCancelledEvent<$variant>>();
            )*

            // All of these are chained in order to be deterministic.
            // The expensive tasks are parallelized internally.
            app.add_systems(FixedUpdate, (
                ($(update_tasks::<$variant>,)*)
                    .chain()
                    .in_set(SimulationSystems::TaskUpdate),
                ($(complete_tasks::<$variant>.run_if(on_message::<TaskCompletedEvent<$variant>>),)*)
                    .chain()
                    .in_set(SimulationSystems::TaskCompletion),
                (
                    task_creation::plan_again.run_if(on_message::<PlanAgainCommand>),
                    waypoints::change_waypoints.run_if(on_message::<ChangeWaypointCommand>),
                    task_creation::create_tasks.run_if(on_message::<InsertTaskIntoQueueCommand>),
                )
                    .chain()
                    .in_set(SimulationSystems::TaskCreation),
                ($(cancel_tasks::<$variant>.run_if(on_message::<TaskCancelledEvent<$variant>>),)*)
                    .chain()
                    .in_set(SimulationSystems::TaskCancellation),
                ($(start_tasks::<$variant>.run_if(on_message::<TaskStartedEvent<$variant>>),)*)
                    .chain()
                    .in_set(SimulationSystems::TaskStart),
            ));
        };
    }

    impl_all_task_kinds!(register_all_tasks);
}

fn update_tasks<Task: TaskLifecycle>(
    params: StaticSystemParam<Task::UpdateParams>,
    ships: Query<&Ship>,
    mut completed_writer: MessageWriter<TaskCompletedEvent<Task>>,
    mut plan_again_writer: MessageWriter<PlanAgainCommand>,
    mut abort_writer: MessageWriter<AbortTasksCommand>,
) {
    // Everything that happens from here on might affect other ships, so the order has to be the same on every machine.
    // It would depend on thread timings otherwise, or on the entities, which are different every time a universe is loaded.
    let mut results = Task::update(params.into_inner());
    results.sort_by_cached_key(|(ship, _)| ships.get((*ship).into()).ok().map(|x| x.id()));

    for (ship, result) in results {
        match result {
            TaskResult::Ongoing => {}
            TaskResult::Finished => {
                completed_writer.write(TaskCompletedEvent::new(ship));
            }
            TaskResult::NeedsNewPlan => {
                plan_again_writer.write(PlanAgainCommand { entity: ship });
            }
            TaskResult::Aborted => {
                abort_writer.write(AbortTasksCommand { entity: ship });
            }
        }
    }
}

/// Removes completed tasks and starts the next one within the queue.
pub(crate) fn complete_tasks<Task: TaskLifecycle>(
    mut commands: Commands,
    mut events: MessageReader<TaskCompletedEvent<Task>>,
    mut ships: Query<(&ShipTask<Task>, &mut TaskQueue)>,
    mut params: StaticSystemParam<Task::CompletionParams>,
    mut started_writers: AllTaskStartedMessageWriters,
    mut abort_writer: MessageWriter<AbortTasksCommand>,
) {
    let mut already_completed = EntityHashSet::default();

    for event in events.read() {
        let ship = event.entity;
        if !already_completed.insert(ship.into()) {
            continue;
        }

        let Ok((task, mut task_queue)) = ships.get_mut(ship.into()) else {
            // The ship has either been destroyed or already stopped working on this.
            continue;
        };

        if let Err(error) = Task::on_completed(ship, task, &mut params) {
            warn_about_error("completing", type_name::<Task>(), ship, error);
            abort_writer.write(AbortTasksCommand { entity: ship });
            continue;
        }

        let mut entity_commands = commands.entity(ship.into());
        entity_commands.remove::<ShipTask<Task>>();
        apply_next_task(
            &mut task_queue,
            ship,
            &mut entity_commands,
            &mut started_writers,
        );
    }
}

pub(crate) fn start_tasks<Task: TaskLifecycle>(
    mut events: MessageReader<TaskStartedEvent<Task>>,
    mut ships: Query<&mut ShipTask<Task>>,
    mut params: StaticSystemParam<Task::StartParams>,
    mut abort_writer: MessageWriter<AbortTasksCommand>,
) {
    for event in events.read() {
        let Ok(mut task) = ships.get_mut(event.entity.into()) else {
            // Might have already been cancelled during the same tick
            continue;
        };

        if let Err(error) = Task::on_started(event.entity, &mut task, &mut params) {
            warn_about_error("starting", type_name::<Task>(), event.entity, error);
            abort_writer.write(AbortTasksCommand {
                entity: event.entity,
            });
        }
    }
}

fn cancel_tasks<Task: TaskLifecycle>(
    mut events: MessageReader<TaskCancelledEvent<Task>>,
    mut params: StaticSystemParam<Task::CancellationParams>,
) {
    for event in events.read() {
        if let Err(error) =
            Task::on_cancelled(event.entity, &event.task_data, event.state, &mut params)
        {
            warn_about_error("cancelling", type_name::<Task>(), event.entity, error);
        }
    }
}

pub(crate) fn warn_about_error(
    action: &str,
    task: &str,
    ship: impl std::fmt::Debug,
    error: BevyError,
) {
    warn!("Error whilst {action} {task} for {ship:?}: {error}");
}
