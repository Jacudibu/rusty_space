use bevy::ecs::entity::EntityHashMap;
use bevy::prelude::Entity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;

/// Keeps track of the targets other ships are already taking care of, so everyone else is able to look for a different one.
///
/// This is derived from the tasks of all ships whenever it's needed, so there's nothing to save or to keep in sync.
#[derive(Default)]
pub(crate) struct Assignments(EntityHashMap<u32>);

impl Assignments {
    /// `get_assignment` returns the target of the provided ship and task, and how much of the target the ship is taking care of.
    pub fn from_tasks<'a>(
        task_queues: impl IntoIterator<Item = (Entity, &'a TaskQueue)>,
        get_assignment: impl Fn(Entity, &TaskKind) -> Option<(Entity, u32)>,
    ) -> Self {
        let mut result = Self::default();
        for (ship, queue) in task_queues {
            for (target, amount) in queue.kinds().filter_map(|x| get_assignment(ship, x)) {
                result.add(target, amount);
            }
        }
        result
    }

    /// Needs to be called for ships that have just been told what to do, as their tasks will only be created later on.
    pub fn add(&mut self, target: impl Into<Entity>, amount: u32) {
        *self.0.entry(target.into()).or_default() += amount;
    }

    pub fn get(&self, target: impl Into<Entity>) -> u32 {
        self.0.get(&target.into()).copied().unwrap_or_default()
    }
}
