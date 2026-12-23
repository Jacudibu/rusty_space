use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query};
use common::components::InSector;
use common::constants::BevyResult;
use common::events::task_events::InsertTaskIntoQueueCommand;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::MoveToSector;

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<'w, 's, (Entity, &'static ShipTask<MoveToSector>, &'static InSector)>,
}

impl TaskLifecycle for MoveToSector {
    type CreationParams = ();
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    /// This only adds the tasks required to travel through the necessary gates, but not this task itself.
    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        _params: &mut (),
    ) -> BevyResult {
        plan.move_to_sector(command.task_data.sector, None)
    }

    /// As this task is never added to a queue by [Self::create_tasks], all we need to do is to verify that we are where we want to be.
    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        params
            .ships
            .iter()
            .map(|(entity, task, in_sector)| {
                let result = if in_sector.sector == task.sector {
                    TaskResult::Finished
                } else {
                    TaskResult::Aborted
                };
                (entity.into(), result)
            })
            .collect()
    }
}
