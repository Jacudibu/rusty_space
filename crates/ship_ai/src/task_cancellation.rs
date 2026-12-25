use crate::TaskKindExt;
use bevy::prelude::{Commands, Message, MessageReader, MessageWriter, Query, debug, info, warn};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::events::task_events::{AllTaskCancelledMessageWriters, CancelledTaskState};
use common::types::entity_wrappers::ShipEntity;

/// The ship should stop doing whatever it is doing right now, and also clear its entire task queue.
/// Won't do anything if the active task cannot be cancelled.
#[derive(Message)]
pub struct CancelActiveTaskCommand {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Removes tasks from a task queue.
#[derive(Message)]
pub struct CancelQueuedTaskCommand {
    /// The affected entity.
    pub entity: ShipEntity,
    /// The index of the task which should be cancelled. This and all following tasks will be removed.
    pub task_position_in_queue: usize,
}

/// Something went wrong, so all tasks of this ship need to be cancelled, no matter whether they usually support that.
#[derive(Message)]
pub(crate) struct AbortTasksCommand {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Completely clears task queues.
pub(crate) fn abort_tasks(
    mut commands: Commands,
    mut messages: MessageReader<AbortTasksCommand>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let Ok(mut queue) = all_task_queues.get_mut(message.entity.into()) else {
            continue;
        };

        debug!("Aborting all tasks of {}", message.entity);
        clear_task_queue(
            &mut commands,
            message.entity,
            &mut queue,
            &mut cancelled_writers,
        );
    }
}

/// Completely clears task queues, as long as the active task may be cancelled.
pub(crate) fn cancel_active_tasks(
    mut commands: Commands,
    mut messages: MessageReader<CancelActiveTaskCommand>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let Ok(mut queue) = all_task_queues.get_mut(message.entity.into()) else {
            warn!("There's no task queue to cancel for {}", message.entity);
            continue;
        };

        let Some(active_task) = queue.active_task() else {
            info!(
                "Cancel task was called on an entity without active task: {}",
                message.entity
            );
            continue;
        };

        if !active_task.can_task_be_cancelled_while_active() {
            warn!(
                "Cancel task was called on an entity with a task which cannot be cancelled: {}",
                message.entity
            );
            continue;
        }

        clear_task_queue(
            &mut commands,
            message.entity,
            &mut queue,
            &mut cancelled_writers,
        );
    }
}

/// Tasks might depend on the outcome of the tasks before them, e.g. selling something that needs to be bought first.
/// That's why they always need to be cancelled in reverse order.
pub(crate) fn clear_task_queue(
    commands: &mut Commands,
    entity: ShipEntity,
    queue: &mut TaskQueue,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    for task in queue.queue.drain(..).rev() {
        cancelled_writers.write_event(entity, task, CancelledTaskState::Queued);
    }

    if let Some(active_task) = queue.take_active_task() {
        stop_active_task(commands, entity, active_task, cancelled_writers);
    }
}

/// Removes the [ShipTask](common::components::ship_task::ShipTask) component and triggers the necessary cleanup.
pub(crate) fn stop_active_task(
    commands: &mut Commands,
    entity: ShipEntity,
    active_task: TaskKind,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    active_task.remove_task_from_entity(&mut commands.entity(entity.into()));
    cancelled_writers.write_event(entity, active_task, CancelledTaskState::Active);
}

pub(crate) fn cancel_queued_tasks(
    mut messages: MessageReader<CancelQueuedTaskCommand>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
    mut cancel_active_task_writer: MessageWriter<CancelActiveTaskCommand>,
) {
    for message in messages.read() {
        let Ok(mut queue) = all_task_queues.get_mut(message.entity.into()) else {
            warn!("There's no task queue to cancel for {}", message.entity);
            continue;
        };

        let mut split_position = message.task_position_in_queue.min(queue.queue.len());

        // If we requested access for the cancelled task, that request needs to be cancelled as well.
        // Otherwise, the ship would block its spot forever.
        while split_position > 0 && is_access_request(&queue.queue[split_position - 1]) {
            split_position -= 1;
        }
        if split_position == 0
            && message.task_position_in_queue < queue.queue.len()
            && queue.active_task().is_some_and(is_access_request)
        {
            cancel_active_task_writer.write(CancelActiveTaskCommand {
                entity: message.entity,
            });
            continue;
        }

        // Reverse order, see [clear_task_queue]
        for task in queue.queue.drain(split_position..).rev() {
            cancelled_writers.write_event(message.entity, task, CancelledTaskState::Queued);
        }
    }
}

fn is_access_request(task: &TaskKind) -> bool {
    matches!(
        task,
        TaskKind::RequestAccess { .. } | TaskKind::AwaitingSignal { .. }
    )
}
