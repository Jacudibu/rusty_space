use crate::task_creation::TaskCreationParams;
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::{Vec2, ops};
use bevy::prelude::{Entity, Query, Res, Time, warn};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{Engine, Rotation, Sector};
use common::constants::BevyResult;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToEntity;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

/// Describes where a ship should go, and what it should do once it is there.
pub(crate) struct MovementTarget {
    /// Relative to the sector of the ship.
    pub local_position: Vec2,
    pub desired_distance: f32,
    pub stop_at_target: bool,
}

impl MovementTarget {
    pub fn stop_at(local_position: Vec2) -> Self {
        Self {
            local_position,
            desired_distance: 0.0,
            stop_at_target: true,
        }
    }
}

/// Adjusts the velocity of a ship so it gets closer to the provided target.
pub(crate) fn move_ship(
    position: &SectorPosition,
    rotation: &Rotation,
    target: MovementTarget,
    engine: &Engine,
    velocity: &mut ShipVelocity,
    delta_seconds: f32,
) -> TaskResult {
    let delta = target.local_position - position.local_position;
    let distance = delta.length() - target.desired_distance;

    let required_rotation_to_face_target =
        calculate_required_rotation_to_face_target(rotation, &delta);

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
    own_rotation: &Rotation,
    delta_position_to_target: &Vec2,
) -> f32 {
    let own_rotation = own_rotation.as_radians() + FRAC_PI_2;
    let ideal_rotation = ops::atan2(delta_position_to_target.y, delta_position_to_target.x);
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
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    sectors: Query<'w, 's, &'static Sector>,
    all_positions: Query<'w, 's, &'static SectorPosition>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<MoveToEntity>,
            &'static SectorPosition,
            &'static Rotation,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for MoveToEntity {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        // TODO: This needs to listen for sector changes if the target isn't stationary
        let target_sector = plan.position_of(self.target)?.sector;

        plan.move_to_sector(target_sector, None)?;
        plan.push(self);
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, position, rotation, engine, mut velocity)| {
                // The target might be moving, and could have left our sector by now.
                let Some(target_position) = params
                    .all_positions
                    .get(task.target.into())
                    .ok()
                    .and_then(|x| x.relative_to(position.sector, &params.sectors))
                else {
                    warn!(
                        "Didn't find the position of {:?}, aborting MoveToEntity task.",
                        task.target
                    );
                    results.add(entity, TaskResult::Aborted);
                    return;
                };

                let result = move_ship(
                    position,
                    rotation,
                    MovementTarget {
                        local_position: target_position,
                        desired_distance: task.desired_distance_to_target,
                        stop_at_target: task.stop_at_target,
                    },
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
                results.add(entity, result);
            },
        );

        results.into_vec()
    }

    fn target_position(&self, positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        positions.get(self.target.into()).ok().copied()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::App;
    use common::types::entity_wrappers::TypedEntity;
    use rstest::rstest;

    fn move_to_station(station: Entity, stop_at_target: bool, distance: f32) -> MoveToEntity {
        MoveToEntity {
            target: TypedEntity::Station(station.into()),
            stop_at_target,
            desired_distance_to_target: distance,
        }
    }

    fn with_offset(position: SectorPosition, offset: Vec2) -> SectorPosition {
        SectorPosition::new(position.sector, position.local_position + offset)
    }

    fn set_position(app: &mut App, entity: Entity, position: SectorPosition) {
        *app.world_mut().get_mut(entity).unwrap() = position;
    }

    #[test]
    fn creation_only_adds_the_task_itself_within_the_same_sector() {
        let (mut app, station, [ship]) = create_app_with_station();

        assert_eq!(
            vec!["MoveToEntity"],
            plan(&mut app, ship, move_to_station(station, true, 0.0))
        );
    }

    #[test]
    fn creation_uses_gates_to_reach_other_sectors() {
        let mut universe = ConnectedSectors::new();
        let (_, gate_in_right_sector) = universe.gates();
        let task = MoveToEntity {
            target: TypedEntity::Gate(gate_in_right_sector.into()),
            stop_at_target: true,
            desired_distance_to_target: 0.0,
        };

        assert_eq!(
            vec!["MoveToEntity", "UseGate", "MoveToEntity"],
            plan(&mut universe.app, universe.ship, task)
        );
    }

    #[test]
    fn creation_fails_if_the_target_does_not_exist() {
        let (mut app, station, [ship]) = create_app_with_station();
        app.world_mut().entity_mut(station).despawn();

        assert!(plan(&mut app, ship, move_to_station(station, true, 0.0)).is_empty());
    }

    #[rstest]
    fn ships_stop_at_the_desired_distance(
        #[values(0.0, 24.0, 100.0)] desired_distance: f32,
        #[values(
            Vec2::new(0.0, 300.0),
            Vec2::new(0.0, -300.0),
            Vec2::new(300.0, 0.0),
            Vec2::new(-200.0, -200.0)
        )]
        offset: Vec2,
    ) {
        let (mut app, station, [ship]) = create_app_with_station();
        let target = position_of(&app, station);
        set_position(&mut app, ship, with_offset(target, offset));

        let task = move_to_station(station, true, desired_distance);
        execute(&mut app, ship, [task.into(), wait(ship)]);
        run_until(&mut app, 1000, "the ship to arrive", |app| {
            !is_executing::<MoveToEntity>(app, ship)
        });

        let deviation = distance(&app, ship, target) - desired_distance;
        assert!(deviation.abs() < 10.0, "Off by {deviation}");
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).forward);
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).angular);
    }

    #[test]
    fn ships_do_not_slow_down_if_they_are_not_supposed_to_stop() {
        let (mut app, station, [ship]) = create_app_with_station();
        let target = position_of(&app, station);
        set_position(&mut app, ship, with_offset(target, Vec2::new(0.0, -300.0)));

        let task = move_to_station(station, false, 0.0);
        execute(&mut app, ship, [task.into(), wait(ship)]);
        let mut previous_velocity = 0.0;
        run_while_executing::<MoveToEntity>(&mut app, ship, |app| {
            let velocity = get::<ShipVelocity>(app, ship).forward;
            assert!(velocity > 0.0 && velocity >= previous_velocity);
            previous_velocity = velocity;
        });

        assert!(get::<ShipVelocity>(&app, ship).forward >= previous_velocity);
        assert!(distance(&app, ship, target) < 10.0);
    }

    #[test]
    fn ships_follow_moving_targets() {
        let (mut app, station, [ship]) = create_app_with_station();
        let task = move_to_station(station, true, 0.0);
        execute(&mut app, ship, [task.into()]);
        run_ticks(&mut app, 10);

        let new_position = with_offset(position_of(&app, station), Vec2::new(300.0, -200.0));
        set_position(&mut app, station, new_position);
        run_until(&mut app, 1000, "the ship to arrive", |app| {
            is_idle(app, ship)
        });

        assert!(distance(&app, ship, new_position) < 10.0);
    }

    #[test]
    fn ships_know_where_targets_in_other_sectors_are() {
        let mut universe = ConnectedSectors::new();
        let (_, gate_in_right_sector) = universe.gates();
        let task = MoveToEntity {
            target: TypedEntity::Gate(gate_in_right_sector.into()),
            stop_at_target: true,
            desired_distance_to_target: 0.0,
        };
        let app = &mut universe.app;
        let start = position_of(app, universe.ship);
        // The gate is on the left side of its own sector, so ships would turn around if they mixed up the sectors.
        assert!(position_of(app, gate_in_right_sector).local_position.x < start.local_position.x);

        execute(app, universe.ship, [task.into()]);
        run_ticks(app, 100);

        let position = position_of(app, universe.ship);
        assert_eq!(start.sector, position.sector);
        assert!(position.local_position.x > start.local_position.x + 10.0);
    }

    #[test]
    fn aborts_if_the_target_is_destroyed() {
        let (mut app, station, [ship]) = create_app_with_station();
        let task = move_to_station(station, true, 0.0);
        execute(&mut app, ship, [task.into(), wait(ship)]);
        run_ticks(&mut app, 10);
        assert!(get::<ShipVelocity>(&app, ship).forward > 0.0);

        app.world_mut().entity_mut(station).despawn();
        app.update();
        assert!(is_idle(&app, ship));

        run_ticks(&mut app, 100);
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).forward);
    }

    #[test]
    fn can_be_cancelled_while_active() {
        let (mut app, station, [ship]) = create_app_with_station();
        let task = move_to_station(station, true, 0.0);
        execute(&mut app, ship, [task.into(), wait(ship)]);

        cancel(&mut app, ship);
        assert!(is_idle(&app, ship));
    }
}
