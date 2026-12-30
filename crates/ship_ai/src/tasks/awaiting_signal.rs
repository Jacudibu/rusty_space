use crate::task_lifecycle::TaskLifecycle;
use crate::utility::launch_costs::LaunchCosts;
use crate::utility::task_result::TaskResult;
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, With, Without};
use common::commands::SendSignalCommand;
use common::components::interaction_queue::InteractionQueue;
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{DockingBay, Gate};
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::{AwaitingSignal, MoveToEntity, RequestAccess, RequestAccessGoal};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    signal_reader: MessageReader<'w, 's, SendSignalCommand>,
    waiting_ships: Query<'w, 's, (Entity, &'static ShipTask<AwaitingSignal>)>,
    all_entities: Query<'w, 's, ()>,
    opened_gates: Query<'w, 's, (), (With<Gate>, Without<DockingBay>)>,
}

#[derive(SystemParam)]
pub struct CancellationParams<'w, 's> {
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    signal_writer: MessageWriter<'w, SendSignalCommand>,
    launch_costs: LaunchCosts<'w, 's>,
}

impl TaskLifecycle for AwaitingSignal {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = CancellationParams<'static, 'static>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let signals: EntityHashSet = params
            .signal_reader
            .read()
            .map(|signal| signal.entity.into())
            .collect();

        params
            .waiting_ships
            .iter()
            .filter_map(|(ship, task)| {
                let from = Entity::from(task.from);
                let result = if signals.contains(&ship) {
                    TaskResult::Finished
                } else if params.all_entities.contains(from) && !params.opened_gates.contains(from)
                {
                    return None;
                } else {
                    // Nobody is left to send us a signal
                    match task.goal {
                        RequestAccessGoal::Undocking => TaskResult::Finished,
                        RequestAccessGoal::Docking | RequestAccessGoal::PlanetOrbit => {
                            TaskResult::Aborted
                        }
                    }
                };
                Some((ship.into(), result))
            })
            .collect()
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut CancellationParams,
    ) -> BevyResult {
        if state == CancelledTaskState::Queued {
            // This is only ever queued right before it becomes active
            return Ok(());
        }

        if task.goal == RequestAccessGoal::Undocking {
            // It's going to pay again if it tries that another time
            params.launch_costs.refund(task.from.into());
        }

        // We might have been granted access already without having noticed, so this isn't just about leaving the queue.
        match task.goal {
            RequestAccessGoal::Docking | RequestAccessGoal::Undocking => {
                if let Ok(mut bay) = params.docking_bays.get_mut(task.from.into()) {
                    bay.cancel_access(ship, &mut params.signal_writer);
                }
            }
            RequestAccessGoal::PlanetOrbit => {
                if let Ok(mut queue) = params.interaction_queues.get_mut(task.from.into()) {
                    queue.cancel_access(ship, &mut params.signal_writer);
                }
            }
        }

        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        let request_access = RequestAccess {
            target: self.from,
            goal: self.goal,
        };

        match self.goal {
            RequestAccessGoal::Undocking => vec![request_access.into()],
            RequestAccessGoal::Docking | RequestAccessGoal::PlanetOrbit => vec![
                MoveToEntity {
                    target: self.from,
                    stop_at_target: true,
                    desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
                }
                .into(),
                request_access.into(),
            ],
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2};
    use common::types::entity_wrappers::TypedEntity;
    use rstest::rstest;

    fn send_signal(app: &mut App, ship: Entity) {
        app.world_mut().write_message(SendSignalCommand {
            entity: ship.into(),
        });
        app.update();
    }

    #[test]
    fn waits_until_the_signal_is_received() {
        let (mut app, station, [ship, other_ship]) = create_app_with_station();
        let task = AwaitingSignal {
            from: TypedEntity::Station(station.into()),
            goal: RequestAccessGoal::Docking,
        };
        execute(&mut app, ship, [task.clone().into(), wait(ship)]);
        execute(&mut app, other_ship, [task.into()]);

        run_ticks(&mut app, 50);
        assert_eq!(2, planned_tasks(&app, ship).len());

        send_signal(&mut app, ship);
        assert_eq!(1, planned_tasks(&app, ship).len());
        assert!(!is_idle(&app, other_ship));
    }

    #[test]
    fn signals_are_ignored_whilst_doing_something_else() {
        let (mut app, _, [ship]) = create_app_with_station();
        let sector = sector_of(&app, ship);
        let task = move_to(sector, Vec2::new(0.0, -300.0));
        execute(&mut app, ship, [task.into(), wait(ship)]);

        send_signal(&mut app, ship);
        run_until(&mut app, 1000, "the ship to arrive", |app| {
            is_executing::<AwaitingSignal>(app, ship)
        });
        run_ticks(&mut app, 10);
        assert!(is_executing::<AwaitingSignal>(&app, ship));
    }

    #[rstest]
    #[case(RequestAccessGoal::Docking)]
    #[case(RequestAccessGoal::Undocking)]
    #[case(RequestAccessGoal::PlanetOrbit)]
    fn cancelling_leaves_the_queue(#[case] goal: RequestAccessGoal) {
        let (mut app, station, [first, second, third]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        assert!(request_access(&mut app, first, station, goal));
        wait_for_access(&mut app, second, station, goal);
        wait_for_access(&mut app, third, station, goal);

        cancel(&mut app, second);
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, second));
        assert!(!is_idle(&app, third), "The spot is still in use");

        // Aborts the first ship while it doesn't know yet that it has already been granted access
        let from = TypedEntity::Station(station.into());
        execute(&mut app, first, [AwaitingSignal { from, goal }.into()]);
        cancel(&mut app, first);
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, third), "It should have been its turn");
    }

    #[test]
    fn cancelling_a_queued_task_does_not_free_the_spot_of_another_ship() {
        let goal = RequestAccessGoal::PlanetOrbit;
        let (mut app, station, [first, second, third]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        assert!(request_access(&mut app, first, station, goal));
        wait_for_access(&mut app, second, station, goal);

        let from = TypedEntity::Station(station.into());
        let queued_task = AwaitingSignal { from, goal }.into();
        execute(&mut app, third, [wait(third), queued_task]);
        abort(&mut app, third);
        run_ticks(&mut app, 2);

        assert!(is_idle(&app, third));
        assert!(!is_idle(&app, second), "The spot is still in use");
    }

    #[rstest]
    #[case(RequestAccessGoal::Docking, &[])]
    #[case(RequestAccessGoal::PlanetOrbit, &[])]
    // Nothing is able to hold us back anymore
    #[case(RequestAccessGoal::Undocking, &["MoveToPosition"])]
    fn does_not_wait_for_something_that_no_longer_exists(
        #[case] goal: RequestAccessGoal,
        #[case] expected: &[&str],
    ) {
        let (mut app, station, [ship]) = create_app_with_station();
        let from = TypedEntity::Station(station.into());
        let sector = sector_of(&app, ship);
        let next_task = move_to(sector, Vec2::new(0.0, -300.0));
        let tasks = [AwaitingSignal { from, goal }.into(), next_task.into()];
        execute(&mut app, ship, tasks);
        run_ticks(&mut app, 10);
        assert!(is_executing::<AwaitingSignal>(&app, ship));

        app.world_mut().entity_mut(station).despawn();
        app.update();
        assert_eq!(expected, planned_tasks(&app, ship));
    }

    #[rstest]
    #[case(RequestAccessGoal::Docking, &["MoveToEntity", "RequestAccess"])]
    #[case(RequestAccessGoal::PlanetOrbit, &["MoveToEntity", "RequestAccess"])]
    #[case(RequestAccessGoal::Undocking, &["RequestAccess"])]
    fn needs_to_request_access_again_after_an_interruption(
        #[case] goal: RequestAccessGoal,
        #[case] expected: &[&str],
    ) {
        let from = TypedEntity::Station(test_utils::mock_entity_id(1));
        let tasks = AwaitingSignal { from, goal }.create_tasks_to_resume();

        assert_eq!(expected, names(&tasks));
        assert!(matches!(
            tasks.last(),
            Some(TaskKind::RequestAccess { data }) if data.goal == goal && data.target == from
        ));
    }
}
