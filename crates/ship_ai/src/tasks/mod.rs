mod attack;
mod awaiting_signal;
mod construct;
mod dock_at_entity;
mod drop_cargo;
mod exchange_wares;
mod follow;
mod harvest_gas;
mod mine_asteroid;
mod move_to_entity;
mod move_to_position;
mod move_to_sector;
mod recycle_wreck;
mod repair;
mod request_access;
mod transfer_items;
mod tug_wreck;
mod undock;
mod use_gate;

use bevy::ecs::system::EntityCommands;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::constants;
use common::events::task_events::AllTaskStartedMessageWriters;
use common::types::entity_wrappers::{ShipEntity, StationEntity, TypedEntity, WreckEntity};
use common::types::ship_tasks::MoveToEntity;

/// Applies the next task in the queue to be the new active task, or sets it to None if the queue is empty.
pub fn apply_next_task(
    task_queue: &mut TaskQueue,
    entity: ShipEntity,
    entity_commands: &mut EntityCommands,
    task_started_event_writers: &mut AllTaskStartedMessageWriters,
) {
    if let Some(next_task) = task_queue.advance() {
        next_task.kind.add_task_to_entity(entity_commands);
        task_started_event_writers.write_event(entity, &next_task.kind);
    }
}

/// Used to resume tasks which require the ship to be close to their target.
/// Tractor beams don't reach any further than that.
pub(crate) fn move_onto_wreck(wreck: WreckEntity) -> MoveToEntity {
    MoveToEntity {
        target: wreck.into(),
        stop_at_target: true,
        desired_distance_to_target: 0.0,
    }
}

pub(crate) fn move_next_to(target: impl Into<TypedEntity>) -> TaskKind {
    MoveToEntity {
        target: target.into(),
        stop_at_target: true,
        desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
    }
    .into()
}

/// Ships don't have to slow down for that, because the station takes care of everything else.
pub(crate) fn move_wreck_to(station: StationEntity) -> MoveToEntity {
    MoveToEntity {
        target: station.into(),
        stop_at_target: false,
        desired_distance_to_target: constants::DISTANCE_TO_DROP_WRECKS,
    }
}

#[cfg(test)]
mod test {
    use crate::tasks::apply_next_task;
    use crate::test_helpers::*;
    use bevy::app::App;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{BevyError, Commands, Query};
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::{QueuedTask, TaskQueue};
    use common::events::task_events::AllTaskStartedMessageWriters;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::NextPersistentIds;
    use common::types::ship_tasks::{
        AwaitingSignal, MoveToEntity, RequestAccess, RequestAccessGoal, Undock, UseGate,
    };
    use std::collections::VecDeque;

    fn apply_task_queue(task_queue: TaskQueue) -> Result<TaskQueue, BevyError> {
        let mut app = App::new();
        test_utils::add_all_event_writers_for_tests(&mut app);

        let entity = {
            let world = app.world_mut();
            let mut commands = world.commands();
            commands.spawn(task_queue).id()
        };

        app.update();

        app.world_mut()
            .run_system_once(
                move |mut all_task_started_event_writers: AllTaskStartedMessageWriters,
                      mut commands: Commands,
                      mut task_queue: Query<&mut TaskQueue>| {
                    let mut task_queue = task_queue.single_mut().unwrap();
                    apply_next_task(
                        &mut task_queue,
                        entity.into(),
                        &mut commands.entity(entity),
                        &mut all_task_started_event_writers,
                    )
                },
            )
            .unwrap();

        let result = app
            .world_mut()
            .query::<&mut TaskQueue>()
            .single(app.world_mut())?;

        Ok(TaskQueue::new(
            result.active_task().cloned(),
            result.queue.clone(),
        ))
    }

    fn undock() -> TaskKind {
        TaskKind::Undock {
            data: Undock {
                start_position: None,
                from: TypedEntity::Station(test_utils::mock_entity_id(1)),
            },
        }
    }

    fn move_to_entity() -> TaskKind {
        TaskKind::MoveToEntity {
            data: MoveToEntity {
                desired_distance_to_target: 0.0,
                target: TypedEntity::Ship(test_utils::mock_entity_id(1)),
                stop_at_target: true,
            },
        }
    }

    #[test]
    fn applying_empty_queue_should_set_active_task_to_none() -> Result<(), BevyError> {
        let task = QueuedTask::new(undock(), &mut NextPersistentIds::default());
        let to_test = apply_task_queue(TaskQueue::new(Some(task), VecDeque::default()))?;

        assert!(to_test.active_task().is_none());
        Ok(())
    }

    #[test]
    fn applying_filled_queue_should_set_active_task_to_first() -> Result<(), BevyError> {
        let mut next_ids = NextPersistentIds::default();
        let tasks = [undock(), move_to_entity()].map(|x| QueuedTask::new(x, &mut next_ids));
        let ids = tasks.each_ref().map(|x| x.id);
        let to_test = apply_task_queue(TaskQueue::new(None, tasks.into()))?;

        assert_eq!(vec!["Undock", "MoveToEntity"], names(to_test.kinds()));
        assert_eq!(Some(ids[0]), to_test.active_task().map(|x| x.id));
        assert_eq!(Some(ids[1]), to_test.queue.front().map(|x| x.id));
        Ok(())
    }

    /// These only ever make sense as a part of something else.
    #[test]
    fn internal_tasks_can_not_be_requested() {
        let (mut app, station, [ship]) = create_app_with_station();
        let target = TypedEntity::Station(station.into());
        let goal = RequestAccessGoal::Undocking;
        let sector = sector_of(&app, ship);

        let tasks = [
            plan(&mut app, ship, AwaitingSignal { from: target, goal }),
            plan(&mut app, ship, RequestAccess { target, goal }),
            plan(
                &mut app,
                ship,
                Undock {
                    start_position: None,
                    from: target,
                },
            ),
            plan(&mut app, ship, UseGate::new(station.into(), sector.into())),
        ];
        assert!(tasks.iter().all(|x| x.is_empty()), "{tasks:?}");
    }
}
