//! Ships don't always have to go to all of their targets, or some of them might be somewhere else by now.
//! They still do everything that comes after that, so only a small part of their tasks has to change.

use crate::TaskKindExt;
use crate::task_cancellation::stop_active_task;
use crate::task_plan::{TaskPlan, TaskPlanner};
use bevy::prelude::{BevyError, Commands, Entity};
use common::components::task_kind::TaskKind;
use common::components::task_queue::{QueuedTask, TaskQueue};
use common::events::task_events::{AllTaskCancelledMessageWriters, CancelledTaskState};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::task_id::TaskId;
use std::ops::Range;

/// Something a ship is going to do, or would do if a waypoint was somewhere else.
#[derive(Clone)]
pub struct PlannedTask {
    /// None if this task isn't part of the [TaskQueue] yet.
    pub id: Option<TaskId>,
    pub kind: TaskKind,
}

impl From<&QueuedTask> for PlannedTask {
    fn from(value: &QueuedTask) -> Self {
        Self {
            id: Some(value.id),
            kind: value.kind.clone(),
        }
    }
}

/// A part of the tasks that's replaced by something else.
#[derive(Clone)]
pub(crate) struct Detour {
    replaced: Range<usize>,
    tasks: Vec<PlannedTask>,
}

impl Detour {
    /// Goes to another position instead of whatever the task at `index` is about, or straight to the next target if there's none.
    ///
    /// Only the way to a target and the way from there to the next one depend on where it is.
    /// The ship ends up at the same position as before after that, so all the other tasks don't have to change.
    pub fn plan(
        planner: &TaskPlanner,
        ship: Entity,
        tasks: &[PlannedTask],
        index: usize,
        new_target: Option<SectorPosition>,
    ) -> Result<Self, BevyError> {
        let mut start = start_of_the_way_to(tasks, index);
        if start == 0 && !tasks[0].kind.can_task_be_cancelled_while_active() {
            // Too late to turn around, the ship is already inside the gate.
            start = 1;
        }
        let mut end = index + 1;
        while end < tasks.len() && is_way_to_another_sector(tasks, end) {
            end += 1;
        }

        let state_after = |amount: usize| {
            let tasks = tasks[..amount].iter().map(|x| &x.kind);
            planner.state_after_tasks(ship, tasks)
        };
        let mut plan = TaskPlan::new(planner, ship, state_after(start)?);
        if let Some(target) = new_target {
            plan.move_to_position(target)?;
        }

        if end > index + 1 || end < tasks.len() {
            let next_target = match tasks.get(end).map(|x| &x.kind) {
                Some(TaskKind::MoveToPosition { data }) => Some(data.sector_position),
                Some(TaskKind::MoveToEntity { data }) => planner.position(data.target),
                Some(TaskKind::Follow { data }) => planner.position(data.target),
                _ => None,
            };
            match next_target {
                Some(x) => plan.move_to_sector(x.sector, Some(x.local_position))?,
                None => plan.move_to_sector(state_after(end)?.position.sector, None)?,
            }
        }

        let tasks = plan.into_tasks().into_iter().map(|kind| PlannedTask {
            // It's still the same waypoint for the player, everything else is just the way there.
            id: match kind {
                TaskKind::MoveToPosition { .. } => tasks[index].id,
                _ => None,
            },
            kind,
        });
        Ok(Self {
            replaced: start..end,
            tasks: tasks.collect(),
        })
    }

    /// Nobody ever arrives at the end of a [TaskKind::Follow], so ships have to stop as soon as there's something else to do.
    ///
    /// # Returns
    /// Everything that has to be changed in order to do that, one after another. The provided `tasks` are already what's left after that.
    pub fn plan_to_stop_following(
        planner: &TaskPlanner,
        ship: Entity,
        tasks: &mut Vec<PlannedTask>,
    ) -> Result<Vec<Self>, BevyError> {
        let mut detours = Vec::new();
        while let Some(index) = tasks.iter().position(is_following) {
            let detour = Self::plan(planner, ship, tasks, index, None)?;
            detour.clone().apply_to(tasks);
            detours.push(detour);
        }
        Ok(detours)
    }

    /// Changes a list of tasks without having an effect on the ship itself.
    pub fn apply_to(self, tasks: &mut Vec<PlannedTask>) {
        tasks.splice(self.replaced, self.tasks);
    }

    /// Changes what the ship is going to do. If there isn't any active task afterwards, it's up to the caller to start the next one.
    pub fn take(
        self,
        ship: ShipEntity,
        queue: &mut TaskQueue,
        commands: &mut Commands,
        next_ids: &mut NextPersistentIds,
        cancelled_writers: &mut AllTaskCancelledMessageWriters,
    ) {
        // The active task isn't part of the inner queue
        let active_tasks = usize::from(queue.active_task().is_some());
        let start = self.replaced.start.saturating_sub(active_tasks);
        let end = self.replaced.end - active_tasks;
        let later_tasks = queue.queue.split_off(end);
        for task in queue.queue.drain(start..).rev() {
            cancelled_writers.write_event(ship, task.kind, CancelledTaskState::Queued);
        }
        if self.replaced.start == 0
            && let Some(active_task) = queue.take_active_task()
        {
            stop_active_task(commands, ship, active_task.kind, cancelled_writers);
        }

        let tasks = self.tasks.into_iter().map(|x| QueuedTask {
            id: x.id.unwrap_or_else(|| next_ids.task()),
            kind: x.kind,
        });
        queue.queue.extend(tasks);
        queue.queue.extend(later_tasks);
    }
}

/// Whether there's still something a ship is able to finish.
/// That's never going to happen for [TaskKind::Follow], so neither that nor the way there count.
pub fn has_tasks_to_finish(queue: &TaskQueue) -> bool {
    let mut tasks: Vec<_> = queue.iter().map(PlannedTask::from).collect();
    while let Some(index) = tasks.iter().position(is_following) {
        tasks.drain(start_of_the_way_to(&tasks, index)..=index);
    }
    !tasks.is_empty()
}

fn is_following(task: &PlannedTask) -> bool {
    matches!(task.kind, TaskKind::Follow { .. })
}

/// The index of the first task that's only there to get to the sector in which another task takes place.
fn start_of_the_way_to(tasks: &[PlannedTask], index: usize) -> usize {
    let mut start = index;
    while start > 0 && is_way_to_another_sector(tasks, start - 1) {
        start -= 1;
    }
    start
}

/// Whether the task is only there to get to another sector, see [TaskPlan::move_to_sector].
fn is_way_to_another_sector(tasks: &[PlannedTask], index: usize) -> bool {
    let is_gate = |index: usize| {
        let task = tasks.get(index).map(|x| &x.kind);
        matches!(task, Some(TaskKind::UseGate { .. }))
    };
    match tasks[index].kind {
        TaskKind::UseGate { .. } => true,
        TaskKind::MoveToEntity { .. } => is_gate(index + 1),
        _ => false,
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::tasks::move_next_to;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::ship_tasks::{Follow, UseGate};
    use rstest::rstest;

    fn follow() -> Vec<TaskKind> {
        let target = Entity::PLACEHOLDER.into();
        vec![Follow { target }.into()]
    }

    fn move_somewhere() -> Vec<TaskKind> {
        vec![move_next_to(TypedEntity::Station(
            Entity::PLACEHOLDER.into(),
        ))]
    }

    fn inside_gate() -> Vec<TaskKind> {
        let gate = Entity::PLACEHOLDER.into();
        vec![UseGate::new(gate, Entity::PLACEHOLDER.into()).into()]
    }

    fn use_gate() -> Vec<TaskKind> {
        [move_somewhere(), inside_gate()].concat()
    }

    #[rstest]
    #[case::idle([], false)]
    #[case::busy([move_somewhere()], true)]
    #[case::following([follow()], false)]
    #[case::on_the_way([use_gate(), use_gate(), follow()], false)]
    #[case::inside_a_gate([inside_gate(), follow()], false)]
    #[case::following_one_after_another([follow(), use_gate(), follow()], false)]
    #[case::going_to_another_sector([use_gate()], true)]
    #[case::going_to_another_sector_afterwards([follow(), use_gate()], true)]
    #[case::stopping_somewhere_before([move_somewhere(), follow()], true)]
    #[case::stopping_somewhere_before([move_somewhere(), use_gate(), follow()], true)]
    #[case::stopping_somewhere_afterwards([follow(), use_gate(), move_somewhere()], true)]
    fn following_can_not_be_finished<const N: usize>(
        #[case] tasks: [Vec<TaskKind>; N],
        #[case] expected: bool,
    ) {
        let mut next_ids = NextPersistentIds::default();
        let tasks = tasks.into_iter().flatten();
        let tasks = tasks.map(|x| QueuedTask::new(x, &mut next_ids));
        let mut queue = TaskQueue::new(None, tasks.collect());
        queue.advance();
        assert_eq!(expected, has_tasks_to_finish(&queue));
    }
}
