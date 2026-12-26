use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_to_entity::{MovementTarget, move_ship};
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, Time};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{Engine, Rotation};
use common::constants::BevyResult;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToPosition;

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<MoveToPosition>,
            &'static SectorPosition,
            &'static Rotation,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for MoveToPosition {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        _ship: ShipEntity,
        _requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        Ok(self.sector_position)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.move_to_position(self.sector_position)
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, position, rotation, engine, mut velocity)| {
                let target_position = task.sector_position;
                if target_position.sector != position.sector {
                    // The task before this one might have been following something into another sector.
                    results.add(entity, TaskResult::NeedsNewPlan);
                    return;
                }

                let result = move_ship(
                    position,
                    rotation,
                    MovementTarget::stop_at(target_position.local_position),
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
                results.add(entity, result);
            },
        );

        results.into_vec()
    }

    fn target_position(&self, _positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        Some(self.sector_position)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::Vec2;
    use rstest::rstest;

    #[test]
    fn creation_only_adds_the_task_itself_within_the_same_sector() {
        let ConnectedSectors {
            mut app,
            ship,
            left_sector,
            ..
        } = ConnectedSectors::new();

        let task = move_to(left_sector, Vec2::new(50.0, 0.0));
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

        let task = move_to(right_sector, Vec2::ZERO);
        assert_eq!(
            vec!["MoveToEntity", "UseGate", "MoveToPosition"],
            plan(&mut app, ship, task)
        );

        // The ship is going to be in the other sector by then, so it needs to use the gate again
        let task = move_to(left_sector, Vec2::ZERO);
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
        let task = move_to(sector, target);
        let target = task.sector_position;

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
        let task = move_to(sector, Vec2::new(0.0, -300.0));
        execute(&mut app, ship, [task.into(), wait(ship)]);

        cancel(&mut app, ship);
        assert!(is_idle(&app, ship));
    }
}
