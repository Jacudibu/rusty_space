use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::tasks::move_next_to;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::task_kind::TaskKind;
use common::components::{Asteroid, AsteroidMiner};
use common::constants;
use common::constants::BevyResult;
use common::events::asteroid_was_fully_mined_event::AsteroidWasFullyMinedEvent;
use common::events::task_events::InsertTaskIntoQueueCommand;
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::simulation_transform::{SimulationScale, SimulationTransform};
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::MineAsteroid;
use economy::Inventory;
use game_data::ItemManifest;

const MILLISECONDS_BETWEEN_UPDATES: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

/// Moves ore from the asteroid into the inventory in case it's time for the next update.
fn mine(
    task: &mut MineAsteroid,
    inventory: &mut Inventory,
    now: CurrentSimulationTimestamp,
    asteroid: &mut Asteroid,
    miner: &AsteroidMiner,
    item_manifest: &ItemManifest,
) -> TaskResult {
    let Some(next_update) = &mut task.next_update else {
        return TaskResult::Ongoing;
    };
    if now.has_not_passed(*next_update) {
        return TaskResult::Ongoing;
    }
    next_update.add_milliseconds(MILLISECONDS_BETWEEN_UPDATES);

    let remaining_space = inventory.remaining_space_for(&asteroid.ore_item_id, item_manifest);
    let mined_amount = miner
        .amount_per_second
        .min(remaining_space)
        .min(asteroid.ore_remaining);

    asteroid.ore_remaining -= mined_amount;
    inventory.add_item(asteroid.ore_item_id, mined_amount, item_manifest);

    if asteroid.ore_remaining == 0 || remaining_space == mined_amount {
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
            &'static mut ShipTask<MineAsteroid>,
            &'static mut Inventory,
            &'static AsteroidMiner,
        ),
    >,
    asteroids: Query<'w, 's, (&'static mut Asteroid, &'static mut SimulationScale)>,
    asteroid_was_fully_mined_writer: MessageWriter<'w, AsteroidWasFullyMinedEvent>,
}

impl TaskLifecycle for MineAsteroid {
    type CreationParams = ();
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        _params: &mut (),
    ) -> BevyResult {
        plan.move_to_entity(command.task_data.target.into())?;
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

    /// This isn't parallelized on purpose: Multiple ships may mine the same asteroid at the same time,
    /// and all of them need to know how much ore the others have left for them.
    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let now = params.simulation_time.now();
        let mut results = Vec::new();

        for (entity, mut task, mut inventory, miner) in params.ships.iter_mut() {
            let Ok((mut asteroid, mut scale)) = params.asteroids.get_mut(task.target.into()) else {
                // Asteroid must have despawned
                results.push((entity.into(), TaskResult::Finished));
                continue;
            };

            let ore_before = asteroid.ore_remaining;
            let result = mine(
                &mut task,
                &mut inventory,
                now,
                &mut asteroid,
                miner,
                &params.item_manifest,
            );

            if asteroid.ore_remaining < ore_before {
                scale.scale = asteroid.scale_depending_on_current_ore_volume();

                if asteroid.ore_remaining == 0 {
                    params
                        .asteroid_was_fully_mined_writer
                        .write(AsteroidWasFullyMinedEvent {
                            asteroid: task.target,
                            despawn_timer: asteroid.despawn_timestamp,
                        });
                }
            }

            if result != TaskResult::Ongoing {
                results.push((entity.into(), result));
            }
        }

        results
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![
            move_next_to(self.target),
            MineAsteroid::new(self.target).into(),
        ]
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.target)
    }
}
