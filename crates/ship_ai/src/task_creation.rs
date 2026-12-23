use crate::TaskKindExt;
use crate::task_cancellation::stop_active_task;
use crate::task_kind_extension::TaskKindExtInternal;
use crate::task_lifecycle::{TaskLifecycle, warn_about_error};
use crate::task_plan::{TaskPlan, TaskPlanner};
use crate::tasks::apply_next_task;
use bevy::ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
use bevy::prelude::{BevyError, Commands, Entity, MessageReader, Query, warn};
use common::components::task_queue::TaskQueue;
use common::constants::BevyResult;
use common::events::task_events::{
    AllTaskCancelledMessageWriters, AllTaskStartedMessageWriters, InsertTaskIntoQueueCommand,
    TaskInsertionMode,
};
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

#[derive(Debug)]
/// Error Type used during TaskCreation.
pub(crate) struct TaskCreationError {
    #[allow(dead_code)] // Used by Debug
    pub entity: Entity,
    #[allow(dead_code)] // Used by Debug
    pub reason: TaskCreationErrorReason,
}

impl Display for TaskCreationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

impl Error for TaskCreationError {}

#[derive(Debug)]
/// An enum to further explain what went wrong during task creation.
pub(crate) enum TaskCreationErrorReason {
    CreationOfThisTaskIsNotSupported,
    OwnEntityNotFound,
    TargetNotFound,
    TargetHasNoDockingBay,
    NoPathToTarget,
    NothingToExchange,
}

/// Everything that's needed to modify the [TaskQueue] of a ship.
#[derive(SystemParam)]
pub(crate) struct TaskQueueParams<'w, 's> {
    commands: Commands<'w, 's>,
    task_queues: Query<'w, 's, &'static mut TaskQueue>,
    started_writers: AllTaskStartedMessageWriters<'w>,
    cancelled_writers: AllTaskCancelledMessageWriters<'w>,
}

/// Listens to [InsertTaskIntoQueueCommand]s and adds all tasks which are necessary to fulfill them to the queue.
pub(crate) fn create_tasks<Task: TaskLifecycle>(
    mut events: MessageReader<InsertTaskIntoQueueCommand<Task>>,
    planner: TaskPlanner,
    mut params: StaticSystemParam<Task::CreationParams>,
    mut queue_params: TaskQueueParams,
) {
    for event in events.read() {
        if let Err(error) =
            create_tasks_for_command(event, &planner, &mut params, &mut queue_params)
        {
            warn_about_error::<Task>("creating", event.entity, error);
        }
    }
}

pub(crate) fn create_tasks_for_command<Task: TaskLifecycle>(
    command: &InsertTaskIntoQueueCommand<Task>,
    planner: &TaskPlanner,
    params: &mut SystemParamItem<Task::CreationParams>,
    queue_params: &mut TaskQueueParams,
) -> BevyResult {
    let Ok(mut queue) = queue_params.task_queues.get_mut(command.entity) else {
        // The ship has been destroyed
        return Ok(());
    };

    match command.insertion_mode {
        TaskInsertionMode::Append => {
            let state = planner.state_after_tasks(command.entity, queue.iter())?;
            let mut plan = TaskPlan::new(planner, command.entity, state);
            Task::create_tasks(command, &mut plan, params)?;
            queue.queue.append(&mut plan.into_tasks());
        }
        TaskInsertionMode::Prepend => {
            let interrupts_active_task = queue
                .active_task()
                .is_some_and(|x| x.can_task_be_cancelled_while_active());

            let state = if interrupts_active_task {
                planner.state_after_tasks(command.entity, std::iter::empty())
            } else {
                // We can't stop right now, so the new tasks need to wait until the active one is done.
                planner.state_after_tasks(command.entity, queue.active_task().into_iter())
            }?;

            let mut plan = TaskPlan::new(planner, command.entity, state);
            Task::create_tasks(command, &mut plan, params)?;

            if interrupts_active_task && let Some(active_task) = queue.take_active_task() {
                for task in active_task.create_tasks_to_resume().into_iter().rev() {
                    queue.queue.push_front(task);
                }
                stop_active_task(
                    &mut queue_params.commands,
                    command.entity.into(),
                    active_task,
                    &mut queue_params.cancelled_writers,
                );
            }

            if let Err(error) = plan.return_to_state(&state, &mut queue.queue) {
                warn!(
                    "Unable to find a way back to the interrupted tasks for {}: {error}",
                    command.entity
                );
            }

            let mut new_queue = plan.into_tasks();
            new_queue.append(&mut queue.queue);
            queue.queue = new_queue;
        }
    }

    if queue.active_task().is_none() {
        apply_next_task(
            &mut queue,
            command.entity.into(),
            &mut queue_params.commands.entity(command.entity),
            &mut queue_params.started_writers,
        );
    }

    Ok(())
}

impl TaskCreationError {
    pub fn into_bevy_error(entity: Entity, reason: TaskCreationErrorReason) -> BevyError {
        Self { entity, reason }.into()
    }
}
