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
use common::constants;
use common::constants::BevyResult;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Follow;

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
            &'static ShipTask<Follow>,
            &'static SectorPosition,
            &'static Rotation,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for Follow {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if self.target == ship {
            return Err(TaskCreationErrorReason::ShipCanNotFollowItself);
        }
        requirements.find(self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        let target = plan.position_of(self.target.into())?;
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
                    // There's nobody left to follow
                    results.add(entity, TaskResult::Finished);
                    return;
                };
                if target_position.sector != position.sector {
                    // It used a gate, so we have to do the same.
                    results.add(entity, TaskResult::NeedsNewPlan);
                    return;
                }

                // Arriving doesn't mean anything, because the target might start moving again at any time.
                move_ship(
                    position,
                    rotation,
                    MovementTarget {
                        local_position: target_position.local_position,
                        desired_distance: constants::DISTANCE_TO_FOLLOWED_SHIP,
                        stop_at_target: true,
                    },
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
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
    use bevy::math::Vec2;
    use bevy::prelude::App;
    use common::commands::{DestroyShipCommand, TaskInsertionMode};
    use common::components::IsDocked;
    use common::components::task_kind::TaskKind;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::{DockAtEntity, UseGate};
    use rstest::rstest;

    const FOLLOW: &str = "Follow";
    const WAYPOINT: &str = "MoveToPosition";
    const GATE: [&str; 2] = ["MoveToEntity", "UseGate"];

    /// All ships are in the left sector, together with a station and a gate to the right one.
    struct Universe {
        app: App,
        leader: Entity,
        follower: Entity,
        station: Entity,
        left_sector: Entity,
        right_sector: Entity,
    }

    impl Universe {
        fn new() -> Self {
            let mut universe = create_test_app();
            universe.sectors.add(LEFT_SECTOR);
            universe.sectors.add(RIGHT_SECTOR);
            universe
                .gate_pairs
                .add(left(100.0, 0.0), right(-100.0, 0.0));
            universe
                .stations
                .add(left(0.0, 100.0), "Station", PersistentFactionId::next())
                .with_basic_modules();
            add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 3);

            let mut app = universe.build();
            let [leader, follower, _] = find_ships(&mut app);
            Self {
                leader,
                follower,
                station: find_by_name(&mut app, "Station"),
                left_sector: find_sector(&mut app, LEFT_SECTOR),
                right_sector: find_sector(&mut app, RIGHT_SECTOR),
                app,
            }
        }

        /// The leader is already in the other sector, whereas the other ship is still on its way to the gate.
        fn with_ships_in_different_sectors() -> Self {
            let mut universe = Self::new();
            let target = move_to(universe.right_sector, Vec2::new(200.0, 0.0));
            universe.lead(target);
            universe.wait_until_leader_is_done();
            universe.follow();
            universe
        }

        fn lead(&mut self, task: impl Into<TaskKind>) {
            plan(&mut self.app, self.leader, task);
        }

        fn wait_until_leader_is_done(&mut self) {
            let leader = self.leader;
            run_until(&mut self.app, 1500, "the leader to be done", |app| {
                is_idle(app, leader)
            });
        }

        fn follow(&mut self) -> Vec<&'static str> {
            self.command(self.following(), TaskInsertionMode::Append)
        }

        fn following(&self) -> Follow {
            Follow {
                target: self.leader.into(),
            }
        }

        /// # Returns
        /// Everything the follower is going to do.
        fn command(
            &mut self,
            task: impl Into<TaskKind>,
            mode: TaskInsertionMode,
        ) -> Vec<&'static str> {
            command(&mut self.app, self.follower, task, mode);
            self.app.update();
            self.tasks()
        }

        fn tasks(&self) -> Vec<&'static str> {
            planned_tasks(&self.app, self.follower)
        }

        fn distance(&self) -> f32 {
            let leader = position_of(&self.app, self.leader);
            distance(&self.app, self.follower, leader)
        }

        /// There's no point in being precise, as long as it's close enough to look like it's following.
        fn assert_is_next_to_leader(&self) {
            let sector_of_leader = sector_of(&self.app, self.leader);
            assert_eq!(sector_of_leader, sector_of(&self.app, self.follower));
            let deviation = self.distance() - constants::DISTANCE_TO_FOLLOWED_SHIP;
            assert!(deviation.abs() < 10.0, "Off by {deviation}");
        }
    }

    #[test]
    fn ships_go_wherever_the_other_one_goes() {
        let mut universe = Universe::new();
        assert_eq!(vec![FOLLOW], universe.follow());

        for (sector, x) in [
            (universe.left_sector, -400.0),
            (universe.right_sector, 200.0),
            (universe.left_sector, 0.0),
        ] {
            universe.lead(move_to(sector, Vec2::new(x, 0.0)));
            universe.wait_until_leader_is_done();
            run_ticks(&mut universe.app, 300);

            assert_eq!(sector, sector_of(&universe.app, universe.leader));
            universe.assert_is_next_to_leader();
            assert_eq!(vec![FOLLOW], universe.tasks());
        }
    }

    /// There's nobody to follow in between the two ends of a gate, so ships have to find out on their own where it leads.
    #[test]
    fn ships_do_not_wait_until_the_other_one_comes_out_of_a_gate() {
        let mut universe = Universe::new();
        universe.follow();
        universe.lead(move_to(universe.right_sector, Vec2::ZERO));
        let leader = universe.leader;
        run_until(&mut universe.app, 1000, "the leader to enter", |app| {
            is_executing::<UseGate>(app, leader)
        });
        universe.app.update();
        assert_eq!([&GATE[..], &[FOLLOW]].concat(), universe.tasks());
    }

    #[test]
    fn docked_ships_are_expected_to_come_back() {
        let mut universe = Universe::new();
        let target = TypedEntity::Station(universe.station.into());
        universe.lead(DockAtEntity { target });
        universe.wait_until_leader_is_done();
        universe.follow();
        run_ticks(&mut universe.app, 200);
        universe.assert_is_next_to_leader();
        assert!(
            universe
                .app
                .world()
                .get::<IsDocked>(universe.follower)
                .is_none()
        );

        universe.lead(move_to(universe.left_sector, Vec2::new(-200.0, 0.0)));
        universe.wait_until_leader_is_done();
        run_ticks(&mut universe.app, 200);
        universe.assert_is_next_to_leader();
    }

    #[test]
    fn ships_have_to_undock_first() {
        let mut universe = Universe::new();
        let (follower, station) = (universe.follower, universe.station);
        dock(&mut universe.app, follower, station);
        let undock = ["RequestAccess", "Undock"];
        assert_eq!([&undock[..], &[FOLLOW]].concat(), universe.follow());

        run_ticks(&mut universe.app, 200);
        universe.assert_is_next_to_leader();
    }

    #[test]
    fn ships_are_idle_once_there_is_nobody_left_to_follow() {
        let mut universe = Universe::new();
        universe.follow();
        universe.app.world_mut().write_message(DestroyShipCommand {
            ship: universe.leader.into(),
        });
        run_ticks(&mut universe.app, 2);
        assert!(universe.tasks().is_empty());
        assert!(!is_executing::<Follow>(&universe.app, universe.follower));
    }

    #[test]
    fn creation_fails_without_a_target() {
        let mut universe = Universe::new();
        universe.app.world_mut().despawn(universe.leader);
        assert!(universe.follow().is_empty());

        universe.leader = universe.follower;
        assert!(universe.follow().is_empty(), "Nobody can follow itself");
    }

    /// They would never get to anything else otherwise.
    #[rstest]
    #[case::same_sector(Universe::new(), |x: &Universe| x.left_sector, &[])]
    #[case::same_sector(Universe::new(), |x: &Universe| x.right_sector, &GATE)]
    #[case::on_the_way_to_another_sector(Universe::with_ships_in_different_sectors(), |x: &Universe| x.left_sector, &[])]
    #[case::on_the_way_to_another_sector(Universe::with_ships_in_different_sectors(), |x: &Universe| x.right_sector, &GATE)]
    fn ships_stop_following_as_soon_as_there_is_something_else_to_do(
        #[case] mut universe: Universe,
        #[case] sector: impl Fn(&Universe) -> Entity,
        #[case] way: &[&str],
    ) {
        universe.follow();
        let target = move_to(sector(&universe), Vec2::new(-200.0, 0.0));
        let tasks = universe.command(target, TaskInsertionMode::Append);
        assert_eq!([way, &[WAYPOINT]].concat(), tasks);

        let follower = universe.follower;
        run_until(&mut universe.app, 1000, "the ship to be done", |app| {
            is_idle(app, follower)
        });
        assert_eq!(sector(&universe), sector_of(&universe.app, follower));
        assert!(
            universe
                .app
                .world()
                .get::<ShipTask<Follow>>(follower)
                .is_none()
        );
    }

    #[test]
    fn ships_keep_following_if_they_are_not_able_to_do_something_else() {
        let mut universe = Universe::new();
        universe.follow();
        let id = task_id(&universe.app, universe.follower, 0);

        let nowhere = DockAtEntity {
            target: TypedEntity::Ship(universe.leader.into()),
        };
        let tasks = universe.command(nowhere, TaskInsertionMode::Append);
        assert_eq!(vec![FOLLOW], tasks);
        assert_eq!(id, task_id(&universe.app, universe.follower, 0));
        assert!(is_executing::<Follow>(&universe.app, universe.follower));
    }

    #[test]
    fn ships_continue_to_follow_after_an_interruption() {
        let mut universe = Universe::new();
        universe.follow();
        let id = task_id(&universe.app, universe.follower, 0);

        let target = move_to(universe.left_sector, Vec2::new(-200.0, 0.0));
        let tasks = universe.command(target, TaskInsertionMode::Prepend);
        assert_eq!(vec![WAYPOINT, FOLLOW], tasks);
        assert_eq!(id, task_id(&universe.app, universe.follower, 1));

        universe.lead(move_to(universe.right_sector, Vec2::ZERO));
        universe.wait_until_leader_is_done();
        run_ticks(&mut universe.app, 500);
        universe.assert_is_next_to_leader();
    }

    /// If it's more important than everything else, it's up to the player to decide when that's over.
    #[test]
    fn other_tasks_are_continued_after_following() {
        let mut universe = Universe::new();
        let position = Vec2::new(-200.0, 0.0);
        let first = move_to(universe.left_sector, position);
        universe.command(first, TaskInsertionMode::Append);
        let tasks = universe.command(universe.following(), TaskInsertionMode::Prepend);
        assert_eq!(vec![FOLLOW, WAYPOINT], tasks);

        universe.lead(move_to(universe.right_sector, Vec2::ZERO));
        universe.wait_until_leader_is_done();
        run_ticks(&mut universe.app, 200);
        universe.assert_is_next_to_leader();

        let last = move_to(universe.right_sector, position);
        let tasks = universe.command(last, TaskInsertionMode::Append);
        let way = [&GATE[..], &[WAYPOINT]].concat();
        assert_eq!([&way[..], &way].concat(), tasks);
    }

    #[test]
    fn ships_are_able_to_follow_somebody_else_instead() {
        let mut universe = Universe::new();
        universe.follow();
        universe.leader = find_by_name(&mut universe.app, "Ship 2");
        assert_eq!(vec![FOLLOW], universe.follow());

        universe.lead(move_to(universe.left_sector, Vec2::new(-200.0, 0.0)));
        universe.wait_until_leader_is_done();
        run_ticks(&mut universe.app, 200);
        universe.assert_is_next_to_leader();
    }
}
