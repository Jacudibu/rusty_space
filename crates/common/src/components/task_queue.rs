use crate::components::task_kind::TaskKind;
use bevy::prelude::Component;
use std::collections::VecDeque;

/// Keeps track of the tasks a ship was... tasked to execute.
#[derive(Component, Default)]
pub struct TaskQueue {
    /// The currently active task. None means the ship is idle.
    ///
    /// This only describes *what* the ship is doing. Everything that changes whilst doing so lives inside the
    /// [ShipTask]<[TaskKindData]> Component, which is always added and removed alongside this.
    /// If you want to filter for idle ships, use [ShipIsIdleFilter].
    active_task: Option<TaskKind>,

    /// A queue of tasks which will be executed in order - usually first in, first out, though some situations might shift priorities.
    pub queue: VecDeque<TaskKind>,
}

impl TaskQueue {
    pub fn new(active_task: Option<TaskKind>, queue: VecDeque<TaskKind>) -> Self {
        Self { active_task, queue }
    }

    #[inline]
    pub fn active_task(&self) -> Option<&TaskKind> {
        self.active_task.as_ref()
    }

    /// All tasks in the order in which they'll be executed, starting with the active one.
    pub fn iter(&self) -> impl Iterator<Item = &TaskKind> {
        self.active_task.iter().chain(self.queue.iter())
    }

    /// Turns the next queued task into the active task and returns it.
    /// Callers are responsible for keeping the [ShipTask] components in sync.
    pub fn advance(&mut self) -> Option<&TaskKind> {
        self.active_task = self.queue.pop_front();
        self.active_task.as_ref()
    }

    /// Removes the active task without advancing to the next one.
    /// Callers are responsible for keeping the [ShipTask] components in sync.
    pub fn take_active_task(&mut self) -> Option<TaskKind> {
        self.active_task.take()
    }
}
