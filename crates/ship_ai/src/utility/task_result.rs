use bevy::utils::Parallel;
use common::types::entity_wrappers::ShipEntity;

/// Simple enum to tell how a task went.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TaskResult {
    Ongoing,
    Finished,

    /// The ship isn't able to continue like this, usually because it has to be in the same sector as its target, but the target went somewhere else.
    ///
    /// The task will be replaced by a new plan to achieve the same thing. All following tasks stay in the queue.
    NeedsNewPlan,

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

    /// Returns all results. Their order depends on the thread timings.
    pub fn into_vec(mut self) -> Vec<(ShipEntity, TaskResult)> {
        let mut result = Vec::new();
        self.results.drain_into(&mut result);
        result
    }
}
