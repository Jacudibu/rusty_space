use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::tasks::move_to_entity::{MovementTarget, move_ship};
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Query, Res, Time};
use common::components::Engine;
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::constants::BevyResult;
use common::events::task_events::InsertTaskIntoQueueCommand;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::MoveToPosition;

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<MoveToPosition>,
            &'static SimulationTransform,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for MoveToPosition {
    type CreationParams = ();
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        _params: &mut (),
    ) -> BevyResult {
        plan.move_to_sector(
            command.task_data.sector_position.sector,
            Some(command.task_data.global_position),
        )?;
        plan.push(command.task_data.clone());
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, task, transform, engine, mut velocity)| {
                let result = move_ship(
                    transform,
                    MovementTarget::stop_at(task.global_position),
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
                results.add(entity, result);
            });

        results.into_sorted()
    }

    fn target_position(&self, _all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        Some(self.global_position)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use rstest::rstest;

    #[test]
    fn creation_only_adds_the_task_itself_within_the_same_sector() {
        let ConnectedSectors {
            mut app,
            ship,
            left_sector,
            ..
        } = ConnectedSectors::new();

        let task = move_to(&app, left_sector, Vec2::new(50.0, 0.0));
        assert_eq!(vec!["MoveToPosition"], plan(&mut app, ship, task));
    }

    #[test]
    fn creation_uses_gates_to_reach_other_sectors() {
        let ConnectedSectors {
            mut app,
            ship,
            left_sector,
            right_sector,
            ..
        } = ConnectedSectors::new();

        let task = move_to(&app, right_sector, Vec2::ZERO);
        assert_eq!(
            vec!["MoveToEntity", "UseGate", "MoveToPosition"],
            plan(&mut app, ship, task)
        );

        // The ship is going to be in the other sector by then, so it needs to use the gate again
        let task = move_to(&app, left_sector, Vec2::ZERO);
        assert_eq!(
            vec!["MoveToEntity", "UseGate", "MoveToPosition"],
            plan(&mut app, ship, task).split_off(3)
        );
    }

    #[rstest]
    #[case(Vec2::new(0.0, 300.0))]
    #[case(Vec2::new(0.0, -300.0))]
    #[case(Vec2::new(300.0, 0.0))]
    #[case(Vec2::new(-300.0, 0.0))]
    #[case(Vec2::new(-200.0, -200.0))]
    #[case(Vec2::new(3.0, 12.0))]
    fn ships_stop_at_the_target(#[case] target: Vec2) {
        let (mut app, _, [ship]) = create_app_with_station();
        let sector = sector_of(&app, ship);
        let task = move_to(&app, sector, target);
        let target = task.global_position;

        execute(&mut app, ship, [task.into(), wait(ship)]);
        run_until(&mut app, 1000, "the ship to arrive", |app| {
            !is_executing::<MoveToPosition>(app, ship)
        });

        assert!(distance(&app, ship, target) < 10.0);
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).forward);
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).angular);
    }

    #[test]
    fn can_be_cancelled_while_active() {
        let (mut app, _, [ship]) = create_app_with_station();
        let sector = sector_of(&app, ship);
        let task = move_to(&app, sector, Vec2::new(0.0, -300.0));
        execute(&mut app, ship, [task.into(), wait(ship)]);

        cancel(&mut app, ship);
        assert!(is_idle(&app, ship));
    }
}
