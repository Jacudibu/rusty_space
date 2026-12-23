use crate::task_creation::TaskCreationErrorReason;
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::{Rot2, Vec2};
use bevy::prelude::{Entity, Query, Res, Time, warn};
use common::components::ship_velocity::ShipVelocity;
use common::components::{Engine, InSector};
use common::constants::BevyResult;
use common::events::task_events::InsertTaskIntoQueueCommand;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::MoveToEntity;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

/// Describes where a ship should go, and what it should do once it is there.
pub(crate) struct MovementTarget {
    pub position: Vec2,
    pub desired_distance: f32,
    pub stop_at_target: bool,
}

impl MovementTarget {
    pub fn stop_at(position: Vec2) -> Self {
        Self {
            position,
            desired_distance: 0.0,
            stop_at_target: true,
        }
    }
}

/// Adjusts the velocity of a ship so it gets closer to the provided target.
pub(crate) fn move_ship(
    transform: &SimulationTransform,
    target: MovementTarget,
    engine: &Engine,
    velocity: &mut ShipVelocity,
    delta_seconds: f32,
) -> TaskResult {
    let delta = target.position - transform.translation;
    let distance = delta.length() - target.desired_distance;

    let required_rotation_to_face_target =
        calculate_required_rotation_to_face_target(transform.rotation, &delta);

    turn_to_target(
        engine,
        velocity,
        delta_seconds,
        required_rotation_to_face_target,
    );

    if are_we_facing_the_target(required_rotation_to_face_target) {
        if target.stop_at_target {
            let distance_to_stop =
                (velocity.forward * velocity.forward) / (2.0 * engine.deceleration);

            let distance_travelled_this_frame = velocity.forward * delta_seconds;

            if distance - distance_travelled_this_frame > distance_to_stop {
                velocity.accelerate(engine, delta_seconds);
            } else {
                velocity.decelerate(engine, delta_seconds);
            }
        } else {
            velocity.accelerate(engine, delta_seconds);
        }
    } else {
        velocity.decelerate(engine, delta_seconds);
    }

    if distance >= 10.0 {
        return TaskResult::Ongoing;
    }

    if !target.stop_at_target {
        TaskResult::Finished
    } else if velocity.forward < 0.3 {
        velocity.halt_all_movement();
        TaskResult::Finished
    } else {
        TaskResult::Ongoing
    }
}

fn turn_to_target(
    engine: &Engine,
    velocity: &mut ShipVelocity,
    delta_seconds: f32,
    angle_difference: f32,
) {
    if angle_difference - velocity.angular > 0.0 {
        velocity.turn_left(engine, delta_seconds);
    } else {
        velocity.turn_right(engine, delta_seconds);
    }
}

fn calculate_required_rotation_to_face_target(
    own_transform_rotation: Rot2,
    delta_position_to_target: &Vec2,
) -> f32 {
    let own_rotation = own_transform_rotation.as_radians() + FRAC_PI_2;
    let ideal_rotation = delta_position_to_target.y.atan2(delta_position_to_target.x);
    let missing_rotation = ideal_rotation - own_rotation;

    // Normalize missing rotation to [-pi, pi]
    if missing_rotation > PI {
        missing_rotation - 2.0 * PI
    } else if missing_rotation < -PI {
        missing_rotation + 2.0 * PI
    } else {
        missing_rotation
    }
}

fn are_we_facing_the_target(angle_difference: f32) -> bool {
    angle_difference.abs() < FRAC_PI_3
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    all_transforms: Query<'w, 's, &'static SimulationTransform>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<MoveToEntity>,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for MoveToEntity {
    type CreationParams = Query<'static, 'static, &'static InSector>;
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        in_sector: &mut Query<&InSector>,
    ) -> BevyResult {
        // TODO: This needs to listen for sector changes if the target isn't stationary
        let target_sector = in_sector
            .get(command.task_data.target.into())
            .map_err(|_| plan.error(TaskCreationErrorReason::TargetNotFound))?
            .sector;

        plan.move_to_sector(target_sector, None)?;
        plan.push(command.task_data.clone());
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, task, engine, mut velocity)| {
                let Ok([transform, target_transform]) =
                    params.all_transforms.get_many([entity, task.target.into()])
                else {
                    warn!(
                        "Didn't find target transform for {:?}, aborting MoveToEntity task.",
                        task.target
                    );
                    results.add(entity, TaskResult::Aborted);
                    return;
                };

                let result = move_ship(
                    transform,
                    MovementTarget {
                        position: target_transform.translation,
                        desired_distance: task.desired_distance_to_target,
                        stop_at_target: task.stop_at_target,
                    },
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
                results.add(entity, result);
            });

        results.into_sorted()
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.target)
    }
}
