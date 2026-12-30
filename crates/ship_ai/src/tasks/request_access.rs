use crate::task_lifecycle::TaskLifecycle;
use crate::utility::launch_costs::LaunchCosts;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, ResMut};
use common::components::interaction_queue::{InteractionQueue, InteractionQueueResult};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::task_queue::{QueuedTask, TaskQueue};
use common::components::{DockingBay, Ship};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::{ComponentWithPersistentId, NextPersistentIds};
use common::types::ship_tasks::{AwaitingSignal, RequestAccess, RequestAccessGoal};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static Ship,
            &'static ShipTask<RequestAccess>,
            &'static mut TaskQueue,
        ),
    >,
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    launch_costs: LaunchCosts<'w, 's>,
    next_ids: ResMut<'w, NextPersistentIds>,
}

impl TaskLifecycle for RequestAccess {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    // Nothing has been requested yet for as long as this is active, so there's nothing to revert either.
    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    /// First come, first served. If multiple ships arrive at once, the order still has to be the same on every machine.
    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let mut results = Vec::new();
        let ships = params
            .ships
            .iter_mut()
            .sort_unstable_by_key::<&Ship, _>(|x| x.id());

        for (entity, _, task, mut task_queue) in ships {
            let ship = ShipEntity::from(entity);
            let target = task.target.into();

            if task.goal == RequestAccessGoal::Undocking && !params.launch_costs.try_pay(target) {
                // Maybe there are enough energy cells during the next tick
                continue;
            }

            let access = match task.goal {
                RequestAccessGoal::Docking => params
                    .docking_bays
                    .get_mut(target)
                    .map(|mut x| x.try_dock(ship)),
                RequestAccessGoal::Undocking => params
                    .docking_bays
                    .get_mut(target)
                    .map(|mut x| x.try_undock(ship))
                    // Whatever we were docked at is gone, so there's nothing that could stop us from leaving
                    .or(Ok(InteractionQueueResult::ProceedImmediately)),
                RequestAccessGoal::PlanetOrbit => params
                    .interaction_queues
                    .get_mut(target)
                    .map(|mut x| x.try_start_interaction(ship)),
            };

            let result = match access {
                Ok(InteractionQueueResult::ProceedImmediately) => TaskResult::Finished,
                Ok(InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue) => {
                    let wait_for_our_turn = TaskKind::AwaitingSignal {
                        data: AwaitingSignal {
                            from: task.target,
                            goal: task.goal,
                        },
                    };
                    let next_task = QueuedTask::new(wait_for_our_turn, &mut params.next_ids);
                    task_queue.queue.push_front(next_task);
                    TaskResult::Finished
                }
                // The target doesn't exist anymore
                Err(_) => TaskResult::Aborted,
            };

            results.push((ship, result));
        }

        results
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::Vec2;
    use common::types::entity_wrappers::TypedEntity;
    use rstest::rstest;

    #[rstest]
    #[case(RequestAccessGoal::Docking)]
    #[case(RequestAccessGoal::Undocking)]
    #[case(RequestAccessGoal::PlanetOrbit)]
    fn only_waits_if_there_is_no_space(#[case] goal: RequestAccessGoal) {
        let (mut app, station, [first, second]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        let target = TypedEntity::Station(station.into());

        for ship in [first, second] {
            // Something that finishes on its own, so it's easy to tell apart from waiting for access
            let sector = sector_of(&app, ship);
            let next_task = move_to(sector, Vec2::new(0.0, -300.0)).into();
            execute(
                &mut app,
                ship,
                [RequestAccess { target, goal }.into(), next_task],
            );
            app.update();
        }

        assert_eq!(vec!["MoveToPosition"], planned_tasks(&app, first));
        assert_eq!(
            vec!["AwaitingSignal", "MoveToPosition"],
            planned_tasks(&app, second)
        );
        let waiting = active::<AwaitingSignal>(&app, second).unwrap();
        assert_eq!(target, waiting.from);
        assert_eq!(goal, waiting.goal);
    }

    #[test]
    fn allowed_ships_occupy_a_spot() {
        let (mut app, station, [ship]) = create_app_with_station();
        app.world_mut()
            .entity_mut(station)
            .insert(InteractionQueue::new(3));

        let task = RequestAccess {
            target: TypedEntity::Station(station.into()),
            goal: RequestAccessGoal::PlanetOrbit,
        };
        execute(&mut app, ship, [task.into()]);
        assert_eq!(
            0,
            get::<InteractionQueue>(&app, station).currently_interacting()
        );
        app.update();

        assert!(is_idle(&app, ship));
        assert_eq!(
            1,
            get::<InteractionQueue>(&app, station).currently_interacting()
        );
    }

    #[test]
    fn full_stations_only_allow_undocking() {
        let (mut app, station, [docked_ship, other_ship]) = create_app_with_station();
        app.world_mut()
            .entity_mut(station)
            .insert(DockingBay::new(1, 4));
        dock(&mut app, docked_ship, station);

        for (ship, goal) in [
            (other_ship, RequestAccessGoal::Docking),
            (docked_ship, RequestAccessGoal::Undocking),
        ] {
            let target = TypedEntity::Station(station.into());
            execute(&mut app, ship, [RequestAccess { target, goal }.into()]);
            app.update();
        }

        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, other_ship));
        assert!(is_idle(&app, docked_ship));
    }

    #[rstest]
    #[case(RequestAccessGoal::Docking, &[])]
    #[case(RequestAccessGoal::PlanetOrbit, &[])]
    // Nothing is able to hold us back anymore
    #[case(RequestAccessGoal::Undocking, &["AwaitingSignal"])]
    fn only_undocking_is_possible_if_the_target_no_longer_exists(
        #[case] goal: RequestAccessGoal,
        #[case] expected: &[&str],
    ) {
        let (mut app, station, [ship]) = create_app_with_station();
        let target = TypedEntity::Station(station.into());
        app.world_mut().entity_mut(station).despawn();

        let task = RequestAccess { target, goal };
        execute(&mut app, ship, [task.into(), wait(ship)]);
        app.update();

        assert_eq!(expected, planned_tasks(&app, ship));
    }
}
