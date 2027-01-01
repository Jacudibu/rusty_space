use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::{Vec2, ops};
use bevy::prelude::{Entity, Query, Res, Time, warn};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{Engine, Rotation};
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

/// Similar to [move_ship], but never arrives: The ship gets close enough, and then keeps facing its target.
pub(crate) fn approach_and_face(
    position: &SectorPosition,
    rotation: &Rotation,
    target: MovementTarget,
    engine: &Engine,
    velocity: &mut ShipVelocity,
    delta_seconds: f32,
) {
    let delta = target.local_position - position.local_position;
    let missing_rotation = calculate_required_rotation_to_face_target(rotation, &delta);
    turn_to_target(engine, velocity, delta_seconds, missing_rotation);

    let distance = delta.length() - target.desired_distance;
    let distance_to_stop = (velocity.forward * velocity.forward) / (2.0 * engine.deceleration);
    let distance_travelled_this_frame = velocity.forward * delta_seconds;
    if are_we_facing_the_target(missing_rotation)
        && distance - distance_travelled_this_frame > distance_to_stop
    {
        velocity.accelerate(engine, delta_seconds);
    } else {
        velocity.decelerate(engine, delta_seconds);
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

    fn check(
        &self,
        _ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find(self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        let target = plan.position_of(self.target)?;
        plan.move_to_sector(target.sector, Some(target.local_position))?;
        plan.push(self);
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, position, rotation, engine, mut velocity)| {
                let Ok(target_position) = params.all_positions.get(task.target.into()) else {
                    warn!(
                        "Didn't find the position of {:?}, aborting MoveToEntity task.",
                        task.target
                    );
                    results.add(entity, TaskResult::Aborted);
                    return;
                };
                if target_position.sector != position.sector {
                    // It used a gate, so we have to do the same.
                    results.add(entity, TaskResult::NeedsNewPlan);
                    return;
                }

                let result = move_ship(
                    position,
                    rotation,
                    MovementTarget {
                        local_position: target_position.local_position,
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
    use common::commands::TaskInsertionMode;
    use common::components::task_kind::TaskKind;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::map_layout::MapLayout;
    use common::types::sector_size::SectorSize;
    use common::types::ship_tasks::UseGate;
    use hexx::Hex;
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

    /// Three sectors in a row, connected by gates. Both ships start in the first one.
    struct Chase {
        app: App,
        ship: Entity,
        target: Entity,
        sectors: [Entity; 3],
    }

    impl Chase {
        fn new() -> Self {
            let mut universe = create_test_app();
            let coordinates = [LEFT_SECTOR, RIGHT_SECTOR, Hex::new(2, 0)];
            for sector in coordinates {
                universe.sectors.add(sector);
            }
            universe
                .gate_pairs
                .add(left(400.0, 0.0), right(-400.0, 0.0));
            universe.gate_pairs.add(
                right(400.0, 0.0),
                LocalHexPosition::new(coordinates[2], Vec2::new(-400.0, 0.0)),
            );
            add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 2);

            let mut app = universe.build();
            let [ship, target] = find_ships(&mut app);
            let sectors = coordinates.map(|x| find_sector(&mut app, x));
            Self {
                app,
                ship,
                target,
                sectors,
            }
        }

        fn append(&mut self, ship: Entity, task: impl Into<TaskKind>) {
            command(&mut self.app, ship, task, TaskInsertionMode::Append);
            self.app.update();
        }

        fn follow(&mut self) {
            let task = MoveToEntity {
                target: TypedEntity::Ship(self.target.into()),
                stop_at_target: true,
                desired_distance_to_target: 0.0,
            };
            self.append(self.ship, task);
        }

        fn set_sector_of_target(&mut self, sector: Entity) {
            let position = SectorPosition::new(sector.into(), Vec2::ZERO);
            set_position(&mut self.app, self.target, position);
        }

        fn run_until_idle(&mut self) {
            let map_layout = MapLayout::default();
            run_until(&mut self.app, 3000, "the ships to arrive", |app| {
                let position = position_of(app, self.ship).local_position;
                let is_using_gate = is_executing::<UseGate>(app, self.ship);
                assert!(is_using_gate || map_layout.is_within_sector(SectorSize::NORMAL, position));
                is_idle(app, self.ship) && is_idle(app, self.target)
            });
        }
    }

    #[rstest]
    #[case::next_sector(1)]
    #[case::the_one_after_that(2)]
    fn ships_follow_their_target_through_gates(#[case] destination: usize) {
        let mut chase = Chase::new();
        let sector = chase.sectors[destination];
        chase.append(chase.target, move_to(sector, Vec2::new(0.0, 200.0)));
        chase.follow();
        // The target hasn't left yet, so nobody knows about the gates we'll need to use.
        assert_eq!(vec!["MoveToEntity"], planned_tasks(&chase.app, chase.ship));

        chase.run_until_idle();

        let position = position_of(&chase.app, chase.target);
        assert_eq!(sector, sector_of(&chase.app, chase.ship));
        assert!(distance(&chase.app, chase.ship, position) < 10.0);
    }

    #[test]
    fn following_someone_through_a_gate_stays_the_same_task() {
        let mut chase = Chase::new();
        let sector = chase.sectors[1];
        chase.follow();
        chase.append(chase.ship, move_to(sector, Vec2::ZERO));
        let ids = [0, 1, 2, 3].map(|x| task_id(&chase.app, chase.ship, x));

        chase.set_sector_of_target(sector);
        chase.app.update();

        assert_eq!(
            vec![
                "MoveToEntity",
                "UseGate",
                "MoveToEntity",
                "MoveToEntity",
                "UseGate",
                "MoveToPosition"
            ],
            planned_tasks(&chase.app, chase.ship)
        );
        assert!(!ids.contains(&task_id(&chase.app, chase.ship, 0)));
        assert!(!ids.contains(&task_id(&chase.app, chase.ship, 1)));
        for (index, id) in ids.into_iter().enumerate() {
            assert_eq!(id, task_id(&chase.app, chase.ship, index + 2));
        }
    }

    /// All of these were planned before it was clear in which sector the ship is going to end up.
    #[rstest]
    fn ships_find_their_way_after_following_someone(
        #[values(0, 1, 2)] destination: usize,
        #[values(1, 2)] sector_of_target: usize,
    ) {
        let mut chase = Chase::new();
        let sector = chase.sectors[destination];
        let task = move_to(sector, Vec2::new(0.0, 200.0));
        let destination = task.sector_position;
        chase.follow();
        chase.append(chase.ship, task);

        chase.set_sector_of_target(chase.sectors[sector_of_target]);
        chase.run_until_idle();

        assert_eq!(sector, sector_of(&chase.app, chase.ship));
        assert!(distance(&chase.app, chase.ship, destination) < 10.0);
    }

    #[rstest]
    #[case::whilst_following(false, &["MoveToEntity", "UseGate", "MoveToEntity", "MoveToPosition"])]
    #[case::before_following(true, &["MoveToPosition", "MoveToEntity", "MoveToPosition"])]
    fn new_tasks_start_where_the_target_is(
        #[case] has_something_else_to_do: bool,
        #[case] expected: &[&str],
    ) {
        let mut chase = Chase::new();
        if has_something_else_to_do {
            chase.append(chase.ship, move_to(chase.sectors[0], Vec2::new(0.0, 300.0)));
        }
        chase.follow();
        chase.set_sector_of_target(chase.sectors[1]);

        // The ship notices that the target has left during the same tick, if it's already on its way
        chase.append(chase.ship, move_to(chase.sectors[1], Vec2::ZERO));

        assert_eq!(expected, planned_tasks(&chase.app, chase.ship));
    }

    #[test]
    fn aborts_if_there_is_no_way_to_follow_the_target() {
        let mut chase = Chase::new();
        chase.follow();
        chase.append(chase.ship, move_to(chase.sectors[0], Vec2::ZERO));

        let unreachable = chase.app.world_mut().spawn_empty().id();
        chase.set_sector_of_target(unreachable);
        chase.app.update();
        assert!(is_idle(&chase.app, chase.ship));
    }

    #[test]
    fn can_be_cancelled_whilst_the_target_leaves_the_sector() {
        let mut chase = Chase::new();
        chase.follow();

        chase.set_sector_of_target(chase.sectors[1]);
        cancel(&mut chase.app, chase.ship);
        assert!(is_idle(&chase.app, chase.ship));

        run_ticks(&mut chase.app, 10);
        assert!(is_idle(&chase.app, chase.ship));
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
