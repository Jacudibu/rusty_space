mod awaiting_signal;
mod construct;
mod dock_at_entity;
mod exchange_wares;
mod harvest_gas;
mod mine_asteroid;
mod move_to_entity;
mod move_to_position;
mod move_to_sector;
mod request_access;
mod undock;
mod use_gate;

use crate::task_kind_extension::TaskKindExtInternal;
use bevy::ecs::system::EntityCommands;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Query};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::constants;
use common::events::task_events::AllTaskStartedMessageWriters;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::{ShipEntity, TypedEntity};
use common::types::ship_tasks::MoveToEntity;

/// Applies the next task in the queue to be the new active task, or sets it to None if the queue is empty.
pub fn apply_next_task(
    task_queue: &mut TaskQueue,
    entity: ShipEntity,
    entity_commands: &mut EntityCommands,
    task_started_event_writers: &mut AllTaskStartedMessageWriters,
) {
    if let Some(next_task) = task_queue.advance() {
        next_task.add_task_to_entity(entity_commands);
        task_started_event_writers.write_event(entity, next_task);
    }
}

fn entity_position(
    all_transforms: &Query<&SimulationTransform>,
    entity: impl Into<Entity>,
) -> Option<Vec2> {
    all_transforms
        .get(entity.into())
        .ok()
        .map(|x| x.translation)
}

/// Used to resume tasks which require the ship to be close to their target.
fn move_next_to(target: impl Into<TypedEntity>) -> TaskKind {
    MoveToEntity {
        target: target.into(),
        stop_at_target: true,
        desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
    }
    .into()
}

#[cfg(test)]
mod test {
    use crate::tasks::apply_next_task;
    use crate::test_helpers::*;
    use bevy::app::App;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{BevyError, Commands, Query};
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::events::task_events::AllTaskStartedMessageWriters;
    use common::types::entity_wrappers::TypedEntity;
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

    #[test]
    fn applying_empty_queue_should_set_active_task_to_none() -> Result<(), BevyError> {
        let to_test = apply_task_queue(TaskQueue::new(
            Some(TaskKind::Undock {
                data: Undock {
                    start_position: None,
                    from: TypedEntity::Station(test_utils::mock_entity_id(1)),
                },
            }),
            VecDeque::default(),
        ))?;

        assert!(to_test.active_task().is_none());
        Ok(())
    }

    #[test]
    fn applying_filled_queue_should_set_active_task_to_first() -> Result<(), BevyError> {
        let to_test = apply_task_queue(TaskQueue::new(
            None,
            vec![
                TaskKind::Undock {
                    data: Undock {
                        start_position: None,
                        from: TypedEntity::Station(test_utils::mock_entity_id(1)),
                    },
                },
                TaskKind::MoveToEntity {
                    data: MoveToEntity {
                        desired_distance_to_target: 0.0,
                        target: TypedEntity::Ship(test_utils::mock_entity_id(1)),
                        stop_at_target: true,
                    },
                },
            ]
            .into(),
        ))?;

        assert!(matches!(
            to_test.active_task(),
            Some(TaskKind::Undock { .. })
        ));
        assert!(matches!(
            to_test.queue.front(),
            Some(TaskKind::MoveToEntity { .. })
        ));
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
