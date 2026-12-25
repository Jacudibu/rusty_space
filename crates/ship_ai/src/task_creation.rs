use crate::TaskKindExt;
use crate::detours::{Detour, PlannedTask};
use crate::task_cancellation::{clear_task_queue, stop_active_task};
use crate::task_kind_extension::TaskKindExtInternal;
use crate::task_lifecycle::warn_about_error;
use crate::task_plan::{TaskPlan, TaskPlanner};
use crate::tasks::apply_next_task;
use crate::tasks::exchange_wares::InventoryParams;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    BevyError, Commands, Entity, Has, Message, MessageReader, Query, Res, ResMut, warn,
};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::celestials::GasGiant;
use common::components::task_kind::TaskKind;
use common::components::task_queue::{QueuedTask, TaskQueue};
use common::components::{AsteroidMiner, GasHarvester, Ship};
use common::constants::BevyResult;
use common::events::task_events::{AllTaskCancelledMessageWriters, AllTaskStartedMessageWriters};
use common::session_data::ShipConfigurationManifest;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::task_id::TaskId;
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

#[derive(Debug)]
/// Error Type used during TaskCreation.
pub(crate) struct TaskCreationError {
    #[allow(dead_code)] // Used by Debug
    pub entity: Entity,
    #[allow(dead_code)] // Used by Debug
    pub reason: TaskCreationErrorReason,
}

impl Display for TaskCreationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

impl Error for TaskCreationError {}

#[derive(Debug)]
/// An enum to further explain what went wrong during task creation.
pub(crate) enum TaskCreationErrorReason {
    CreationOfThisTaskIsNotSupported,
    OwnEntityNotFound,
    TargetNotFound,
    TargetHasNoDockingBay,
    NoPathToTarget,
    NothingToExchange,
    ShipCanNotFollowItself,
    ShipIsNotEquippedForThis,
    TargetDoesNotProvideThis,
}

/// The parameters of [TaskLifecycle::create_tasks].
///
/// Commands are executed one after another, no matter which kind of task they ask for. That's why all tasks share these.
#[derive(SystemParam)]
pub(crate) struct TaskCreationParams<'w, 's> {
    pub inventories: InventoryParams<'w, 's>,
    pub equipment: ShipEquipment<'w, 's>,
    pub gas_giants: Query<'w, 's, &'static GasGiant>,
}

/// Knows what ships are able to do. Transporters aren't going to be of much use on an asteroid.
#[derive(SystemParam)]
pub(crate) struct ShipEquipment<'w, 's> {
    ships: Query<'w, 's, (&'static Ship, Has<AsteroidMiner>, Has<GasHarvester>)>,
    configurations: Res<'w, ShipConfigurationManifest>,
}

impl ShipEquipment<'_, '_> {
    pub fn can_mine_asteroids(&self, ship: ShipEntity) -> bool {
        self.ships.get(ship.into()).is_ok_and(|x| x.1)
    }

    pub fn can_harvest_gas(&self, ship: ShipEntity) -> bool {
        self.ships.get(ship.into()).is_ok_and(|x| x.2)
    }

    pub fn can_construct(&self, ship: ShipEntity) -> bool {
        self.ships
            .get(ship.into())
            .ok()
            .and_then(|x| self.configurations.get_by_id(&x.0.config_id()))
            .is_some_and(|x| x.computed_stats.build_power.is_some())
    }
}

/// Fills the [TaskQueue]s of ships.
#[derive(SystemParam)]
pub(crate) struct TaskCreator<'w, 's> {
    pub params: TaskCreationParams<'w, 's>,
    planner: TaskPlanner<'w, 's>,
    commands: Commands<'w, 's>,
    next_ids: ResMut<'w, NextPersistentIds>,
    task_queues: Query<'w, 's, (Entity, &'static mut TaskQueue)>,
    started_writers: AllTaskStartedMessageWriters<'w>,
    cancelled_writers: AllTaskCancelledMessageWriters<'w>,
}

/// Executes all [InsertTaskIntoQueueCommand]s in the order in which they have been sent.
pub(crate) fn create_tasks(
    mut commands: MessageReader<InsertTaskIntoQueueCommand>,
    mut task_creator: TaskCreator,
) {
    for command in commands.read() {
        if let Err(error) = task_creator.execute(command) {
            warn_about_error("creating", command.task.name(), command.entity, error);
        }
    }
}

/// The ship isn't able to complete its active task anymore, unless it does something else first.
#[derive(Message)]
pub(crate) struct PlanAgainCommand {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Executes all [PlanAgainCommand]s in the order in which they have been sent.
pub(crate) fn plan_again(
    mut commands: MessageReader<PlanAgainCommand>,
    mut task_creator: TaskCreator,
) {
    for command in commands.read() {
        task_creator.plan_again(command);
    }
}

impl TaskCreator<'_, '_> {
    pub fn task_queues(&self) -> impl Iterator<Item = (Entity, &TaskQueue)> {
        self.task_queues.iter()
    }

    /// Adds all tasks which are necessary to fulfill the command to the queue.
    /// The queue stays as it is if this returns an error.
    pub fn execute(&mut self, command: &InsertTaskIntoQueueCommand) -> BevyResult {
        let ship = command.entity;
        let Ok((_, mut queue)) = self.task_queues.get_mut(ship) else {
            // The ship has been destroyed
            return Ok(());
        };

        match command.insertion_mode {
            TaskInsertionMode::Append => {
                let mut previous_tasks = queue.iter().map(PlannedTask::from).collect();
                let detours =
                    Detour::plan_to_stop_following(&self.planner, ship, &mut previous_tasks)?;
                let state = self
                    .planner
                    .state_after_tasks(ship, previous_tasks.iter().map(|x| &x.kind))?;
                let mut plan = TaskPlan::new(&self.planner, ship, state);
                command.task.create_tasks(&mut plan, &mut self.params)?;
                let tasks = plan.into_tasks().into_iter();

                for detour in detours {
                    detour.take(
                        ship.into(),
                        &mut queue,
                        &mut self.commands,
                        &mut self.next_ids,
                        &mut self.cancelled_writers,
                    );
                }
                let tasks = tasks.map(|x| QueuedTask::new(x, &mut self.next_ids));
                queue.queue.extend(tasks);
            }
            TaskInsertionMode::Prepend => {
                let interrupts_active_task = queue
                    .active_task()
                    .is_some_and(|x| x.kind.can_task_be_cancelled_while_active());

                let state = if interrupts_active_task {
                    self.planner.state_after_tasks(ship, std::iter::empty())
                } else {
                    // We can't stop right now, so the new tasks need to wait until the active one is done.
                    self.planner
                        .state_after_tasks(ship, queue.active_task().iter().map(|x| &x.kind))
                }?;

                let mut plan = TaskPlan::new(&self.planner, ship, state)
                    .followed_by(queue.queue.iter().map(|x| &x.kind));
                command.task.create_tasks(&mut plan, &mut self.params)?;

                if interrupts_active_task && let Some(active_task) = queue.take_active_task() {
                    let tasks = active_task.kind.create_tasks_to_resume().into_iter();
                    put_back(&mut queue, active_task.id, tasks, &mut self.next_ids);
                    stop_active_task(
                        &mut self.commands,
                        ship.into(),
                        active_task.kind,
                        &mut self.cancelled_writers,
                    );
                }

                if let Err(error) = plan.return_to_state(&state, &mut queue.queue) {
                    warn!("Unable to find a way back to the interrupted tasks for {ship}: {error}");
                }

                let later_tasks = std::mem::take(&mut queue.queue);
                let tasks = plan.into_tasks().into_iter();
                let tasks = tasks.map(|x| QueuedTask::new(x, &mut self.next_ids));
                queue.queue = tasks.chain(later_tasks).collect();
            }
        }

        if queue.active_task().is_none() {
            apply_next_task(
                &mut queue,
                ship.into(),
                &mut self.commands.entity(ship),
                &mut self.started_writers,
            );
        }

        Ok(())
    }

    /// Replaces the active task with everything that's necessary to achieve the same thing from where we are right now.
    ///
    /// The tasks after it stay as they are. If they relied on ending up in another sector, they are going to ask for a new plan themselves.
    fn plan_again(&mut self, command: &PlanAgainCommand) {
        let ship = command.entity;
        let Ok((_, mut queue)) = self.task_queues.get_mut(ship.into()) else {
            return;
        };
        let Some(active_task) = queue.active_task().cloned() else {
            // Has been cancelled in the meantime
            return;
        };

        let state = self
            .planner
            .state_after_tasks(ship.into(), std::iter::empty());
        let tasks = state.and_then(|state| {
            let mut plan = TaskPlan::new(&self.planner, ship.into(), state)
                .followed_by(queue.queue.iter().map(|x| &x.kind));
            let task = active_task.kind.clone();
            task.create_tasks(&mut plan, &mut self.params)?;
            Ok(plan.into_tasks().into_iter())
        });

        match tasks {
            Ok(tasks) => {
                queue.take_active_task();
                stop_active_task(
                    &mut self.commands,
                    ship,
                    active_task.kind,
                    &mut self.cancelled_writers,
                );
                put_back(&mut queue, active_task.id, tasks, &mut self.next_ids);
                apply_next_task(
                    &mut queue,
                    ship,
                    &mut self.commands.entity(ship.into()),
                    &mut self.started_writers,
                );
            }
            Err(error) => {
                warn_about_error("planning", active_task.kind.name(), ship, error);
                clear_task_queue(
                    &mut self.commands,
                    ship,
                    &mut queue,
                    &mut self.cancelled_writers,
                );
            }
        }
    }
}

/// Puts something that was already part of the queue back to the front.
///
/// The last one of these tasks is what the ship has been doing all along, everything else is just the way there.
/// It stays the same task for the player, so it also keeps its id.
fn put_back(
    queue: &mut TaskQueue,
    id: TaskId,
    tasks: impl DoubleEndedIterator<Item = TaskKind>,
    next_ids: &mut NextPersistentIds,
) {
    let mut id = Some(id);
    for kind in tasks.rev() {
        let id = id.take().unwrap_or_else(|| next_ids.task());
        queue.queue.push_front(QueuedTask { id, kind });
    }
}

impl TaskCreationError {
    pub fn into_bevy_error(entity: Entity, reason: TaskCreationErrorReason) -> BevyError {
        Self { entity, reason }.into()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2};
    use common::components::InSector;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::ship_tasks::{DockAtEntity, MineAsteroid, MoveToPosition};
    use rstest::rstest;

    const MOVE: &str = "MoveToPosition";
    const DOCK: [&str; 3] = ["MoveToEntity", "RequestAccess", "DockAtEntity"];
    const UNDOCK: [&str; 2] = ["RequestAccess", "Undock"];

    fn create_app() -> (App, Entity, TaskKind, TaskKind) {
        let (app, station, [ship]) = create_app_with_station();
        let sector = get::<InSector<Ship>>(&app, ship).sector();

        let dock = DockAtEntity {
            target: TypedEntity::Station(station.into()),
        };
        let go_away = move_to(sector.into(), Vec2::new(0.0, -200.0));
        (app, ship, dock.into(), go_away.into())
    }

    /// There's usually more than one command per tick as soon as there's more than one player.
    #[rstest]
    #[case::append(TaskInsertionMode::Append)]
    #[case::prepend(TaskInsertionMode::Prepend)]
    fn commands_of_the_same_tick_are_executed_in_the_order_in_which_they_were_sent(
        #[case] mode: TaskInsertionMode,
    ) {
        let expected_when_docking_first = [&DOCK[..], &UNDOCK, &[MOVE]].concat();
        let expected_when_docking_last = [&[MOVE], &DOCK[..]].concat();

        for dock_first in [true, false] {
            let (mut app, ship, dock, go_away) = create_app();
            let commands = if dock_first {
                [dock, go_away]
            } else {
                [go_away, dock]
            };
            for task in commands {
                command(&mut app, ship, task, mode);
            }
            app.update();

            // Prepending puts the latest command to the front
            let is_docking_first = dock_first == matches!(mode, TaskInsertionMode::Append);
            let expected = if is_docking_first {
                &expected_when_docking_first
            } else {
                &expected_when_docking_last
            };
            assert_eq!(expected, &planned_tasks(&app, ship));
        }
    }

    /// None of the ships in here has a mining laser.
    #[test]
    fn ships_continue_with_their_work_when_asked_for_something_they_can_not_do() {
        let (mut app, ship, _, go_away) = create_app();
        let asteroid = app.world_mut().spawn_empty().id();
        command(&mut app, ship, go_away, TaskInsertionMode::Append);
        app.update();
        let id = task_id(&app, ship, 0);

        let mine = MineAsteroid::new(asteroid.into());
        command(&mut app, ship, mine, TaskInsertionMode::Prepend);
        app.update();

        assert_eq!(vec![MOVE], planned_tasks(&app, ship));
        assert_eq!(id, task_id(&app, ship, 0));
        assert!(is_executing::<MoveToPosition>(&app, ship));
    }

    #[test]
    fn invalid_commands_do_not_affect_the_ones_after_them() {
        let (mut app, ship, dock, go_away) = create_app();
        let other_ship = app.world_mut().spawn_empty().id();
        let nowhere = DockAtEntity {
            target: TypedEntity::Station(other_ship.into()),
        };

        command(&mut app, ship, nowhere, TaskInsertionMode::Append);
        command(&mut app, other_ship, dock, TaskInsertionMode::Append);
        command(&mut app, ship, go_away, TaskInsertionMode::Append);
        app.update();

        assert_eq!(vec![MOVE], planned_tasks(&app, ship));
    }
}
