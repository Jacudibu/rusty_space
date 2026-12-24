use crate::components::task_kind::TaskKind;
use crate::impl_all_task_kinds;
use crate::types::entity_wrappers::ShipEntity;
use crate::types::ship_tasks::{
    AwaitingSignal, Construct, DockAtEntity, ExchangeWares, HarvestGas, MineAsteroid, MoveToEntity,
    MoveToPosition, MoveToSector, RequestAccess, ShipTaskData, Undock, UseGate,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Message, MessageWriter};
use serde::{Deserialize, Serialize};
use std::marker::PhantomData;

pub mod event_kind {
    pub struct Started;
    pub struct Completed;
}

/// Indicates that a new active Task was just started.
pub type TaskStartedEvent<T> = TaskEvent<T, event_kind::Started>;
/// Indicates that an active Task was just completed.
pub type TaskCompletedEvent<T> = TaskEvent<T, event_kind::Completed>;

/// Generic base class for all task-related events which don't require to contain a copy of the task data.
/// Use [TaskStartedEvent], [TaskCompletedEvent] for better readability.
#[derive(Message, Copy, Clone)]
pub struct TaskEvent<Task: ShipTaskData, Kind> {
    /// The type of [ShipTask].
    task_data: PhantomData<Task>,
    /// See [event_kind] for the various kinds of TaskEvents we got.
    kind: PhantomData<Kind>,
    /// The entity connected to this task.
    pub entity: ShipEntity,
}

impl<Task: ShipTaskData, Kind> TaskEvent<Task, Kind> {
    pub fn new(entity: ShipEntity) -> Self {
        Self {
            entity,
            task_data: PhantomData,
            kind: PhantomData,
        }
    }
}

/// What was the state of a task when it got cancelled?
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum CancelledTaskState {
    /// The task was being executed. This also happens if it was merely interrupted and is going to be resumed later on.
    Active,
    /// The task was waiting inside the [TaskQueue].
    Queued,
}

/// Indicates that a Task has been removed from an entity without being completed.
/// This usually happens due to entity destruction or user interaction.
#[derive(Message, Clone)]
pub struct TaskCancelledEvent<Task: ShipTaskData> {
    /// The entity connected to this task.
    pub entity: ShipEntity,
    /// The type of [ShipTask].
    pub task_data: Task,
    /// Was this task already being executed?
    pub state: CancelledTaskState,
}

/// Event to add a series of new tasks into a [TaskQueue] in order to execute the provided task.
/// Adding the target task is enough!
///
/// e.g. adding [ExchangeWares] automatically populates the task queue with tasks to move and dock at the target.
///
/// This isn't generic on purpose: That way, all commands end up in the same place, and are executed in the order in which
/// they have been sent.
#[derive(Message, Clone)]
pub struct InsertTaskIntoQueueCommand {
    /// The entity which should receive the task
    pub entity: Entity,
    /// The task which should be inserted into the queue.
    pub task: TaskKind,
    /// How should the task be inserted?
    pub insertion_mode: TaskInsertionMode,
}

/// Specifies how tasks in [InsertTaskIntoQueueCommand]s should be inserted into the queue.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum TaskInsertionMode {
    /// Appends the tasks to the end of the list
    Append,
    /// Prepends the tasks to the start of the list.
    /// Interrupts the active task if possible, which is then resumed after the new tasks have been completed.
    Prepend,
    // TODO: Implementing Replace is a headache I don't want to go through right now
    // /// Clears the entire task queue before adding this new task.
    // Replace,
}

/// Creates TaskMessageWriters and methods for them.
macro_rules! impl_task_events {
    ($(($variant:ident, $snake_case_variant:ident)),*) => {
        /// A [SystemParam] collection of all [TaskStartedEvent] MessageWriters.
        /// Right now this needs to be passed into all behaviors to initiate new tasks.
        #[derive(SystemParam)]
        pub struct AllTaskStartedMessageWriters<'w> {
            $(pub $snake_case_variant: MessageWriter<'w, TaskStartedEvent<$variant>>),*
        }

        impl<'w> AllTaskStartedMessageWriters<'w> {
            /// Writes a [TaskStartedEvent] into the respective [MessageWriter].
            pub fn write_event(&mut self, entity: ShipEntity, task: &TaskKind) {
                match task {
                    $(TaskKind::$variant { .. } => {
                        self.$snake_case_variant.write(TaskStartedEvent::new(entity));
                    }),*
                }
            }
        }

        /// A [SystemParam] collection of all [TaskCancelledEvent] MessageWriters.
        /// These are called after a task was removed from an entity or its task queue.
        #[derive(SystemParam)]
        pub struct AllTaskCancelledMessageWriters<'w> {
            $(pub $snake_case_variant: MessageWriter<'w, TaskCancelledEvent<$variant>>),*
        }

        impl<'w> AllTaskCancelledMessageWriters<'w> {
            /// Writes a [TaskCancelledEvent] into the respective [MessageWriter].
            pub fn write_event(&mut self, entity: ShipEntity, task: TaskKind, state: CancelledTaskState) {
                match task {
                    $(TaskKind::$variant { data } => {
                        self.$snake_case_variant.write(TaskCancelledEvent { entity, task_data: data, state });
                    }),*
                }
            }
        }
    };
}

impl_all_task_kinds!(impl_task_events);
