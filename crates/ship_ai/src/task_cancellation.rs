use crate::TaskKindExt;
use crate::task_kind_extension::TaskKindExtInternal;
use bevy::prelude::{Commands, Message, MessageReader, MessageWriter, Query, debug, info, warn};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::events::task_events::{AllTaskCancelledMessageWriters, CancelledTaskState};
use common::types::entity_wrappers::ShipEntity;

/// Send this event in order to request a ship to stop doing whatever it is doing right now, and also clear its entire task queue.
/// Won't do anything if the active task cannot be cancelled.
#[derive(Message)]
pub struct TaskCancellationWhileActiveRequest {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Send this event in order to request removing tasks from a task queue.
#[derive(Message)]
pub struct TaskCancellationWhileInQueueRequest {
    /// The affected entity.
    pub entity: ShipEntity,
    /// The index of the task which should be cancelled. This and all following tasks will be removed.
    pub task_position_in_queue: usize,
}

/// Something went wrong, so all tasks of this ship need to be cancelled, no matter whether they usually support that.
#[derive(Message)]
pub(crate) struct AbortTasksRequest {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Completely clears task queues.
pub(crate) fn handle_abort_requests(
    mut commands: Commands,
    mut events: MessageReader<AbortTasksRequest>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for event in events.read() {
        let Ok(mut queue) = all_task_queues.get_mut(event.entity.into()) else {
            continue;
        };

        debug!("Aborting all tasks of {}", event.entity);
        clear_task_queue(
            &mut commands,
            event.entity,
            &mut queue,
            &mut cancelled_writers,
        );
    }
}

/// Completely clears task queues, as long as the active task may be cancelled.
pub(crate) fn handle_task_cancellation_while_active_requests(
    mut commands: Commands,
    mut events: MessageReader<TaskCancellationWhileActiveRequest>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for event in events.read() {
        let Ok(mut queue) = all_task_queues.get_mut(event.entity.into()) else {
            warn!("There's no task queue to cancel for {}", event.entity);
            continue;
        };

        let Some(active_task) = queue.active_task() else {
            info!(
                "Cancel task was called on an entity without active task: {}",
                event.entity
            );
            continue;
        };

        if !active_task.can_task_be_cancelled_while_active() {
            warn!(
                "Cancel task was called on an entity with a task which cannot be cancelled: {}",
                event.entity
            );
            continue;
        }

        clear_task_queue(
            &mut commands,
            event.entity,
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

/// Removes the [ShipTask](crate::utility::ship_task::ShipTask) component and triggers the necessary cleanup.
pub(crate) fn stop_active_task(
    commands: &mut Commands,
    entity: ShipEntity,
    active_task: TaskKind,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    active_task.remove_task_from_entity(&mut commands.entity(entity.into()));
    cancelled_writers.write_event(entity, active_task, CancelledTaskState::Active);
}

pub(crate) fn handle_task_cancellation_while_in_queue_requests(
    mut events: MessageReader<TaskCancellationWhileInQueueRequest>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
    mut cancel_everything_writer: MessageWriter<TaskCancellationWhileActiveRequest>,
) {
    for event in events.read() {
        let Ok(mut queue) = all_task_queues.get_mut(event.entity.into()) else {
            warn!("There's no task queue to cancel for {}", event.entity);
            continue;
        };

        let mut split_position = event.task_position_in_queue.min(queue.queue.len());

        // If we requested access for the cancelled task, that request needs to be cancelled as well.
        // Otherwise, the ship would block its spot forever.
        while split_position > 0 && is_access_request(&queue.queue[split_position - 1]) {
            split_position -= 1;
        }
        if split_position == 0
            && event.task_position_in_queue < queue.queue.len()
            && queue.active_task().is_some_and(is_access_request)
        {
            cancel_everything_writer.write(TaskCancellationWhileActiveRequest {
                entity: event.entity,
            });
            continue;
        }

        // Reverse order, see [clear_task_queue]
        for task in queue.queue.drain(split_position..).rev() {
            cancelled_writers.write_event(event.entity, task, CancelledTaskState::Queued);
        }
    }
}

fn is_access_request(task: &TaskKind) -> bool {
    matches!(
        task,
        TaskKind::RequestAccess { .. } | TaskKind::AwaitingSignal { .. }
    )
}
