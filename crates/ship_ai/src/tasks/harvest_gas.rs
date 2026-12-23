use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::tasks::move_next_to;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::GasHarvester;
use common::components::interaction_queue::InteractionQueue;
use common::components::task_kind::TaskKind;
use common::constants;
use common::constants::BevyResult;
use common::events::send_signal_event::SendSignalEvent;
use common::events::task_events::{CancelledTaskState, InsertTaskIntoQueueCommand};
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::{HarvestGas, RequestAccess, RequestAccessGoal};
use economy::Inventory;
use game_data::ItemManifest;

const MILLISECONDS_BETWEEN_UPDATES: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

fn harvest(
    task: &mut HarvestGas,
    inventory: &mut Inventory,
    now: CurrentSimulationTimestamp,
    harvester: &GasHarvester,
    item_manifest: &ItemManifest,
) -> TaskResult {
    let Some(next_update) = &mut task.next_update else {
        return TaskResult::Ongoing;
    };
    if now.has_not_passed(*next_update) {
        return TaskResult::Ongoing;
    }
    next_update.add_milliseconds(MILLISECONDS_BETWEEN_UPDATES);

    let remaining_space = inventory.remaining_space_for(&task.gas, item_manifest);
    let harvested_amount = harvester.amount_per_second.min(remaining_space);
    inventory.add_item(task.gas, harvested_amount, item_manifest);

    if remaining_space == harvested_amount {
        TaskResult::Finished
    } else {
        TaskResult::Ongoing
    }
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    item_manifest: Res<'w, ItemManifest>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static mut ShipTask<HarvestGas>,
            &'static mut Inventory,
            &'static GasHarvester,
        ),
    >,
}

#[derive(SystemParam)]
pub struct LeaveOrbitParams<'w, 's> {
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    signal_writer: MessageWriter<'w, SendSignalEvent>,
}

impl LeaveOrbitParams<'_, '_> {
    /// Makes room for the next ship.
    fn leave_orbit(&mut self, task: &HarvestGas) -> BevyResult {
        self.interaction_queues
            .get_mut(task.target.into())?
            .finish_interaction(&mut self.signal_writer);
        Ok(())
    }
}

impl TaskLifecycle for HarvestGas {
    type CreationParams = ();
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = LeaveOrbitParams<'static, 'static>;
    type CancellationParams = LeaveOrbitParams<'static, 'static>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        _params: &mut (),
    ) -> BevyResult {
        let target = command.task_data.target.into();
        plan.move_to_entity(target)?;
        plan.push(RequestAccess {
            target,
            goal: RequestAccessGoal::PlanetOrbit,
        });
        plan.push(command.task_data.clone());
        Ok(())
    }

    fn on_started(
        _ship: ShipEntity,
        task: &mut Self,
        simulation_time: &mut Res<SimulationTime>,
    ) -> BevyResult {
        task.next_update = Some(
            simulation_time
                .now()
                .add_milliseconds(MILLISECONDS_BETWEEN_UPDATES),
        );
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let now = params.simulation_time.now();

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, mut task, mut inventory, harvester)| {
                let result = harvest(
                    &mut task,
                    &mut inventory,
                    now,
                    harvester,
                    &params.item_manifest,
                );
                results.add(entity, result);
            });

        results.into_sorted()
    }

    fn on_completed(_ship: ShipEntity, task: &Self, params: &mut LeaveOrbitParams) -> BevyResult {
        params.leave_orbit(task)
    }

    fn on_cancelled(
        _ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut LeaveOrbitParams,
    ) -> BevyResult {
        match state {
            CancelledTaskState::Active => params.leave_orbit(task),
            // We don't have access yet
            CancelledTaskState::Queued => Ok(()),
        }
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![
            move_next_to(self.target),
            RequestAccess {
                target: self.target.into(),
                goal: RequestAccessGoal::PlanetOrbit,
            }
            .into(),
            HarvestGas::new(self.target, self.gas).into(),
        ]
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.target)
    }
}
