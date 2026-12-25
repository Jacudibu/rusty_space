use crate::components::task_kind::TaskKind;
use crate::types::persistent_entity_id::NextPersistentIds;
use crate::types::task_id::TaskId;
use bevy::prelude::Component;
use std::collections::VecDeque;

/// A single entry of a [TaskQueue].
#[derive(Clone)]
pub struct QueuedTask {
    pub id: TaskId,
    pub kind: TaskKind,
}

impl QueuedTask {
    pub fn new(kind: TaskKind, next_ids: &mut NextPersistentIds) -> Self {
        Self {
            id: next_ids.task(),
            kind,
        }
    }
}

/// Keeps track of the tasks a ship was... tasked to execute.
#[derive(Component, Default)]
pub struct TaskQueue {
    /// The currently active task. None means the ship is idle.
    ///
    /// This only describes *what* the ship is doing. Everything that changes whilst doing so lives inside the
    /// [ShipTask]<[TaskKindData]> Component, which is always added and removed alongside this.
    /// If you want to filter for idle ships, use [ShipIsIdleFilter].
    active_task: Option<QueuedTask>,

    /// A queue of tasks which will be executed in order - usually first in, first out, though some situations might shift priorities.
    pub queue: VecDeque<QueuedTask>,
}

impl TaskQueue {
    pub fn new(active_task: Option<QueuedTask>, queue: VecDeque<QueuedTask>) -> Self {
        Self { active_task, queue }
    }

    #[inline]
    pub fn active_task(&self) -> Option<&QueuedTask> {
        self.active_task.as_ref()
    }

    /// All tasks in the order in which they'll be executed, starting with the active one.
    pub fn iter(&self) -> impl Iterator<Item = &QueuedTask> {
        self.active_task.iter().chain(self.queue.iter())
    }

    /// Same as [Self::iter], for everyone who doesn't care about ids.
    pub fn kinds(&self) -> impl Iterator<Item = &TaskKind> {
        self.iter().map(|x| &x.kind)
    }

    /// Turns the next queued task into the active task and returns it.
    /// Callers are responsible for keeping the [ShipTask] components in sync.
    pub fn advance(&mut self) -> Option<&QueuedTask> {
        self.active_task = self.queue.pop_front();
        self.active_task.as_ref()
    }

    /// Removes the active task without advancing to the next one.
    /// Callers are responsible for keeping the [ShipTask] components in sync.
    pub fn take_active_task(&mut self) -> Option<QueuedTask> {
        self.active_task.take()
    }
}
