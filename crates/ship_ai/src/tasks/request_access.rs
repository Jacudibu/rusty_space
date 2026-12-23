use crate::task_lifecycle::TaskLifecycle;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query};
use common::components::DockingBay;
use common::components::interaction_queue::{InteractionQueue, InteractionQueueResult};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::{AwaitingSignal, RequestAccess, RequestAccessGoal};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<RequestAccess>,
            &'static mut TaskQueue,
        ),
    >,
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
}

impl TaskLifecycle for RequestAccess {
    type CreationParams = ();
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    // Nothing has been requested yet for as long as this is active, so there's nothing to revert either.
    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let mut results = Vec::new();

        for (entity, task, mut task_queue) in params.ships.iter_mut() {
            let ship = ShipEntity::from(entity);
            let target = task.target.into();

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
                    task_queue.queue.push_front(TaskKind::AwaitingSignal {
                        data: AwaitingSignal {
                            from: task.target,
                            goal: task.goal,
                        },
                    });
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
