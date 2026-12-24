use crate::components::task_kind::TaskKind;
use bevy::prelude::{Entity, Message};
use serde::{Deserialize, Serialize};

/// Adds a series of new tasks into a [TaskQueue](crate::components::task_queue::TaskQueue) in order to execute the provided task.
/// Adding the target task is enough!
///
/// e.g. adding [ExchangeWares](crate::types::ship_tasks::ExchangeWares) automatically populates the task queue with tasks to move and dock at the target.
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
