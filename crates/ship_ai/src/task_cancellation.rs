use crate::TaskKindExt;
use bevy::prelude::{Commands, Message, MessageReader, Query, debug, warn};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::events::task_events::{AllTaskCancelledMessageWriters, CancelledTaskState};
use common::types::entity_wrappers::ShipEntity;
use common::types::task_id::TaskId;

/// The ship should stop working on a task. Everything after it will be cancelled as well.
///
/// Won't do anything if the ship is already done with this task, or if it can't be cancelled while it's active.
#[derive(Message)]
pub struct CancelTaskCommand {
    /// The affected entity.
    pub entity: ShipEntity,
    /// One of the tasks inside its [TaskQueue].
    pub task: TaskId,
}

/// Something went wrong, so all tasks of this ship need to be cancelled, no matter whether they usually support that.
#[derive(Message)]
pub(crate) struct AbortTasksCommand {
    /// The affected entity.
    pub entity: ShipEntity,
}

/// Completely clears task queues.
pub(crate) fn abort_tasks(
    mut commands: Commands,
    mut messages: MessageReader<AbortTasksCommand>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let Ok(mut queue) = all_task_queues.get_mut(message.entity.into()) else {
            continue;
        };

        debug!("Aborting all tasks of {}", message.entity);
        clear_task_queue(
            &mut commands,
            message.entity,
            &mut queue,
            &mut cancelled_writers,
        );
    }
}

/// Executes all [CancelTaskCommand]s in the order in which they have been sent.
pub(crate) fn cancel_requested_tasks(
    mut commands: Commands,
    mut messages: MessageReader<CancelTaskCommand>,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let ship = message.entity;
        let Ok(mut queue) = all_task_queues.get_mut(ship.into()) else {
            warn!("There's no task queue to cancel for {ship}");
            continue;
        };

        let Some(mut position) = queue.iter().position(|x| x.id == message.task) else {
            // Players don't see that right away, so it's nothing to worry about.
            debug!("{ship} is already done with {:?}", message.task);
            continue;
        };

        // If we requested access for the cancelled task, that request needs to be cancelled as well.
        // Otherwise, the ship would block its spot forever.
        while position > 0
            && queue
                .kinds()
                .nth(position - 1)
                .is_some_and(is_access_request)
        {
            position -= 1;
        }

        let is_active = position == 0;
        if !is_active {
            remove_queued_tasks(ship, &mut queue, position - 1, &mut cancelled_writers);
        } else if queue
            .active_task()
            .is_some_and(|x| x.kind.can_task_be_cancelled_while_active())
        {
            clear_task_queue(&mut commands, ship, &mut queue, &mut cancelled_writers);
        } else {
            warn!("The active task of {ship} can't be cancelled");
        }
    }
}

/// Drops everything the ship was about to do. If it can't stop right now, it's still going to finish its active task.
pub(crate) fn cancel_all_tasks(
    commands: &mut Commands,
    entity: ShipEntity,
    queue: &mut TaskQueue,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    if queue
        .active_task()
        .is_some_and(|x| x.kind.can_task_be_cancelled_while_active())
    {
        clear_task_queue(commands, entity, queue, cancelled_writers);
    } else {
        remove_queued_tasks(entity, queue, 0, cancelled_writers);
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
    remove_queued_tasks(entity, queue, 0, cancelled_writers);

    if let Some(active_task) = queue.take_active_task() {
        stop_active_task(commands, entity, active_task.kind, cancelled_writers);
    }
}

/// Removes the task at the given position, and everything after it. See [clear_task_queue] for the reason why this is reversed.
fn remove_queued_tasks(
    entity: ShipEntity,
    queue: &mut TaskQueue,
    first: usize,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    for task in queue.queue.drain(first..).rev() {
        cancelled_writers.write_event(entity, task.kind, CancelledTaskState::Queued);
    }
}

/// Removes the [ShipTask](common::components::ship_task::ShipTask) component and triggers the necessary cleanup.
pub(crate) fn stop_active_task(
    commands: &mut Commands,
    entity: ShipEntity,
    active_task: TaskKind,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    active_task.remove_task_from_entity(&mut commands.entity(entity.into()));
    cancelled_writers.write_event(entity, active_task, CancelledTaskState::Active);
}

fn is_access_request(task: &TaskKind) -> bool {
    matches!(
        task,
        TaskKind::RequestAccess { .. } | TaskKind::AwaitingSignal { .. }
    )
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::platform::collections::HashSet;
    use bevy::prelude::{App, Entity, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::DockingBay;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::ship_tasks::{DockAtEntity, RequestAccessGoal};
    use rstest::rstest;

    /// The ship is on its way to the first of three positions. The ids belong to these.
    fn create_busy_ship() -> (App, Entity, [TaskId; 3]) {
        let (mut app, _, [ship]) = create_app_with_station();
        let sector = sector_of(&app, ship);
        for x in [-50.0, -100.0, -150.0] {
            let task = move_to(sector, Vec2::new(x, 0.0));
            command(&mut app, ship, task, TaskInsertionMode::Append);
        }
        app.update();
        let ids = [0, 1, 2].map(|x| task_id(&app, ship, x).unwrap());
        (app, ship, ids)
    }

    fn ids(app: &App, ship: Entity) -> Vec<TaskId> {
        get::<TaskQueue>(app, ship).iter().map(|x| x.id).collect()
    }

    fn cancel_by_id(app: &mut App, ship: Entity, task: TaskId) {
        app.world_mut().write_message(CancelTaskCommand {
            entity: ship.into(),
            task,
        });
        app.update();
    }

    #[rstest]
    #[case::active(0)]
    #[case::queued(1)]
    #[case::last(2)]
    fn cancels_the_task_and_everything_after_it(#[case] position: usize) {
        let (mut app, ship, tasks) = create_busy_ship();
        cancel_by_id(&mut app, ship, tasks[position]);
        assert_eq!(&tasks[..position], ids(&app, ship));
    }

    /// Ships never wait for players. By the time a command arrives, they might have already completed something.
    #[test]
    fn other_tasks_can_be_completed_in_the_meantime() {
        let (mut app, ship, [first, second, third]) = create_busy_ship();
        run_until(&mut app, 1000, "the first task to be done", |app| {
            task_id(app, ship, 0) != Some(first)
        });
        assert_eq!(vec![second, third], ids(&app, ship));

        cancel_by_id(&mut app, ship, first);
        assert_eq!(vec![second, third], ids(&app, ship));

        cancel_by_id(&mut app, ship, third);
        assert_eq!(vec![second], ids(&app, ship));
    }

    #[test]
    fn interrupted_tasks_keep_their_id() {
        let (mut app, ship, tasks) = create_busy_ship();
        let detour = move_to(sector_of(&app, ship), Vec2::new(0.0, -100.0));
        command(&mut app, ship, detour, TaskInsertionMode::Prepend);
        app.update();

        let ids = ids(&app, ship);
        assert_eq!(4, ids.len());
        assert_eq!(tasks, ids[1..]);
        assert_eq!(4, ids.iter().collect::<HashSet<_>>().len());
    }

    /// Sometimes there's more to do than just to continue.
    #[test]
    fn the_way_back_to_interrupted_tasks_has_its_own_ids() {
        let (mut app, _, [ship]) = create_app_with_station();
        execute(&mut app, ship, [wait(ship)]);
        let interrupted_task = task_id(&app, ship, 0).unwrap();

        let detour = move_to(sector_of(&app, ship), Vec2::new(0.0, -100.0));
        command(&mut app, ship, detour, TaskInsertionMode::Prepend);
        app.update();

        assert_eq!(
            vec!["MoveToPosition", "MoveToEntity", "RequestAccess"],
            planned_tasks(&app, ship)
        );
        let ids = ids(&app, ship);
        assert_eq!(interrupted_task, ids[2]);
        assert_eq!(3, ids.iter().collect::<HashSet<_>>().len());
    }

    /// Ships would block their spot forever if they asked for access, but never showed up.
    #[test]
    fn there_is_no_request_for_access_without_the_task_after_it() {
        let (mut app, station, [ship]) = create_app_with_station();
        let target = TypedEntity::Station(station.into());
        assert_eq!(
            vec!["MoveToEntity", "RequestAccess", "DockAtEntity"],
            plan(&mut app, ship, DockAtEntity { target })
        );

        let dock = task_id(&app, ship, 2).unwrap();
        cancel_by_id(&mut app, ship, dock);
        assert_eq!(vec!["MoveToEntity"], planned_tasks(&app, ship));
    }

    #[test]
    fn ships_stop_waiting_for_access_once_they_do_not_need_it_anymore() {
        let (mut app, station, [first, second]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        let goal = RequestAccessGoal::Docking;
        assert!(request_access(&mut app, first, station, goal));
        wait_for_access(&mut app, second, station, goal);

        let target = TypedEntity::Station(station.into());
        enqueue(&mut app, second, [DockAtEntity { target }.into()]);

        let dock = task_id(&app, second, 1).unwrap();
        cancel_by_id(&mut app, second, dock);
        assert!(is_idle(&app, second));
        let docking_bay = get::<DockingBay>(&app, station);
        assert_eq!(0, docking_bay.dock_queue().count());
    }
}
