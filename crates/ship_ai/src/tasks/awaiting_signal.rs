use crate::task_lifecycle::TaskLifecycle;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{MessageReader, MessageWriter, Query, With};
use common::components::DockingBay;
use common::components::interaction_queue::InteractionQueue;
use common::components::task_kind::TaskKind;
use common::constants;
use common::constants::BevyResult;
use common::events::send_signal_event::SendSignalEvent;
use common::events::task_events::CancelledTaskState;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::{AwaitingSignal, MoveToEntity, RequestAccess, RequestAccessGoal};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    signal_reader: MessageReader<'w, 's, SendSignalEvent>,
    waiting_ships: Query<'w, 's, (), With<ShipTask<AwaitingSignal>>>,
}

#[derive(SystemParam)]
pub struct CancellationParams<'w, 's> {
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    signal_writer: MessageWriter<'w, SendSignalEvent>,
}

impl TaskLifecycle for AwaitingSignal {
    type CreationParams = ();
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = CancellationParams<'static, 'static>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        params
            .signal_reader
            .read()
            .filter(|signal| params.waiting_ships.contains(signal.entity.into()))
            .map(|signal| (signal.entity, TaskResult::Finished))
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
