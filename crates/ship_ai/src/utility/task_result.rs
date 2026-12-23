use bevy::utils::Parallel;
use common::types::entity_wrappers::ShipEntity;

/// Simple enum to tell how a task went.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TaskResult {
    Ongoing,
    Finished,

    /// Aborting is a special case: Something went wrong, it was unexpected, and unless the user triggered it, it should probably be logged.
    /// Maybe the target entity was suddenly missing (destroyed), certain components could not be found, or due to travel settings, the target has become unreachable.
    ///
    /// Whatever it may be, this and all following tasks will be cancelled, so the ship's behavior can decide what to do next.
    Aborted,
}

/// Collects [TaskResult]s during parallel iteration.
#[derive(Default)]
pub struct ParallelTaskResults {
    results: Parallel<Vec<(ShipEntity, TaskResult)>>,
}

impl ParallelTaskResults {
    pub fn add(&self, ship: impl Into<ShipEntity>, result: TaskResult) {
        if result != TaskResult::Ongoing {
            self.results.borrow_local_mut().push((ship.into(), result));
        }
    }

    /// Returns all results, sorted by entity. Without sorting, the order would depend on the thread timings.
    pub fn into_sorted(mut self) -> Vec<(ShipEntity, TaskResult)> {
        let mut result = Vec::new();
        self.results.drain_into(&mut result);
        result.sort_unstable_by_key(|(ship, _)| *ship);
        result
    }
}
