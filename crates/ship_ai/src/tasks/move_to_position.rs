use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::tasks::move_to_entity::{MovementTarget, move_ship};
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Query, Res, Time};
use common::components::Engine;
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
