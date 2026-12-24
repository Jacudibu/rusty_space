use crate::TaskKindExt;
use crate::task_lifecycle::TaskLifecycle;
use crate::tasks::dock_at_entity;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, MessageWriter, Query, Res, Time};
use common::commands::SendSignalCommand;
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, Engine, IsDocked, Rotation, Sector, SimulationScale};
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Undock;
use std::f32::consts::FRAC_PI_2;

fn run(
    task: &ShipTask<Undock>,
    position: &SectorPosition,
    scale: &mut SimulationScale,
    velocity: &mut ShipVelocity,
    engine: &Engine,
    delta_seconds: f32,
) -> TaskResult {
    velocity.accelerate(engine, delta_seconds);

    let Some(start_position) = task.start_position else {
        // We just started and aren't even initialized yet
        return TaskResult::Ongoing;
    };

    let ratio = start_position.distance_squared(position.local_position)
        / constants::DOCKING_DISTANCE_TO_STATION_SQUARED;
    if ratio > 1.0 {
        scale.scale = 1.0;
        TaskResult::Finished
    } else {
        dock_at_entity::scale_based_on_docking_distance(scale, ratio);
        TaskResult::Ongoing
    }
}

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    commands: Commands<'w, 's>,
    task_queues: Query<'w, 's, &'static TaskQueue>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    sectors: Query<'w, 's, &'static Sector>,
    all_positions: Query<'w, 's, &'static mut SectorPosition>,
    rotations: Query<'w, 's, &'static mut Rotation>,
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<Undock>,
            &'static SectorPosition,
            &'static mut SimulationScale,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

#[derive(SystemParam)]
pub struct FreeSlotParams<'w, 's> {
    signal_writer: MessageWriter<'w, SendSignalCommand>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
}

impl TaskLifecycle for Undock {
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = FreeSlotParams<'static, 'static>;
    type CancellationParams = FreeSlotParams<'static, 'static>;

    fn on_started(ship: ShipEntity, task: &mut Self, params: &mut StartParams) -> BevyResult {
        let task_queue = params.task_queues.get(ship.into())?;

        // Whatever we were docked at might not exist anymore, but that shouldn't stop us from leaving
        let origin = params
            .all_positions
            .get(task.from.into())
            .or_else(|_| params.all_positions.get(ship.into()))
            .copied()?;

        let all_positions = params.all_positions.as_readonly();
        let target_position = task_queue
            .queue
            .iter()
            .find_map(|x| x.kind.task_target_position(&all_positions))
            .and_then(|x| x.relative_to(origin.sector, &params.sectors));

        // Leave towards wherever we need to go next, or away from the center of the sector
        let direction =
            target_position.map_or(origin.local_position, |x| x - origin.local_position);
        *params.all_positions.get_mut(ship.into())? = origin;
        *params.rotations.get_mut(ship.into())? =
            Rotation::from_radians(direction.to_angle() - FRAC_PI_2);
        task.start_position = Some(origin.local_position);

        params.commands.entity(ship.into()).remove::<IsDocked>();

        if let Ok(mut docking_bay) = params.docking_bays.get_mut(task.from.into()) {
            docking_bay.start_undocking(ship);
        }

        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, position, mut scale, engine, mut velocity)| {
                results.add(
                    entity,
                    run(
                        task,
                        position,
                        &mut scale,
                        &mut velocity,
                        engine,
                        delta_seconds,
                    ),
                );
            },
        );

        results.into_vec()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut FreeSlotParams) -> BevyResult {
        if let Ok(mut docking_bay) = params.docking_bays.get_mut(task.from.into()) {
            docking_bay.finish_undocking(ship, &mut params.signal_writer);
        }

        Ok(())
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut FreeSlotParams,
    ) -> BevyResult {
        match state {
            CancelledTaskState::Active => Self::on_completed(ship, task, params),
            // We don't have access yet
            CancelledTaskState::Queued => Ok(()),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2};
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::{DockAtEntity, RequestAccessGoal};
    use persistence::data::ShipBehaviorSaveData;
    use rstest::rstest;

    fn undock_from(station: Entity) -> Undock {
        Undock {
            from: TypedEntity::Station(station.into()),
            start_position: None,
        }
    }

    #[rstest]
    #[case(Vec2::new(200.0, 0.0))]
    #[case(Vec2::new(-200.0, 0.0))]
    #[case(Vec2::new(0.0, 200.0))]
    #[case(Vec2::new(0.0, -200.0))]
    #[case(Vec2::new(-100.0, 100.0))]
    fn ships_leave_towards_their_next_target(#[case] offset: Vec2) {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);

        let station_position = position_of(&app, station);
        let next_task = move_to(
            station_position.sector.into(),
            station_position.local_position + offset,
        );
        let tasks = [undock_from(station).into(), next_task.into()];
        execute(&mut app, ship, tasks);

        assert!(app.world().get::<IsDocked>(ship).is_none());
        assert!(get::<DockingBay>(&app, station).docked().is_empty());
        assert_eq!(
            Some(station_position.local_position),
            active::<Undock>(&app, ship).unwrap().start_position
        );
        assert_eq!(0.0, distance(&app, ship, station_position));

        run_until(&mut app, 1000, "the ship to undock", |app| {
            !is_executing::<Undock>(app, ship)
        });
        let direction =
            (position_of(&app, ship).local_position - station_position.local_position).normalize();
        assert!(direction.distance(offset.normalize()) < 0.05);
    }

    #[test]
    fn ships_leave_away_from_the_center_of_the_sector_if_there_is_no_next_target() {
        let mut universe = create_test_app();
        universe.sectors.add(RIGHT_SECTOR);
        let faction = PersistentFactionId::next();
        universe
            .stations
            .add(right(0.0, 200.0), "Station", faction)
            .with_basic_modules();
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            right(0.0, 0.0),
            0.0,
            "Ship",
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
        let mut app = universe.build();
        let station = find_by_name(&mut app, "Station");
        let ship = find_by_name(&mut app, "Ship");
        dock(&mut app, ship, station);

        execute(&mut app, ship, [undock_from(station).into(), wait(ship)]);

        let direction = get::<Rotation>(&app, ship).forward();
        assert!(direction.distance(Vec2::Y) < 0.001, "{direction:?}");
    }

    #[test]
    fn ships_reappear_whilst_leaving() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);
        execute(&mut app, ship, [undock_from(station).into(), wait(ship)]);

        let scale = |app: &App| get::<SimulationScale>(app, ship).scale;
        let mut previous_scale = scale(&app);
        assert_eq!(0.0, previous_scale);

        let station_position = position_of(&app, station);
        run_while_executing::<Undock>(&mut app, ship, |app| {
            assert!(scale(app) >= previous_scale);
            previous_scale = scale(app);
        });

        assert_eq!(1.0, scale(&app));
        assert!(distance(&app, ship, station_position) >= constants::DOCKING_DISTANCE_TO_STATION);
    }

    #[test]
    fn ships_reappear_even_if_they_leave_within_a_single_tick() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);
        app.world_mut().entity_mut(ship).insert(Engine {
            max_speed: 10_000.0,
            acceleration: 100_000.0,
            deceleration: 100_000.0,
            max_angular_speed: 1.0,
            angular_acceleration: 1.0,
        });

        execute(&mut app, ship, [undock_from(station).into(), wait(ship)]);
        run_ticks(&mut app, 2);

        assert!(!is_executing::<Undock>(&app, ship));
        assert_eq!(1.0, get::<SimulationScale>(&app, ship).scale);
    }

    #[test]
    fn completion_makes_room_for_the_next_ship() {
        let (mut app, station, [first, second]) = create_app_with_station();
        dock(&mut app, first, station);
        limit_access_to_one_ship(&mut app, station);
        assert!(request_access(
            &mut app,
            first,
            station,
            RequestAccessGoal::Undocking
        ));
        wait_for_access(&mut app, second, station, RequestAccessGoal::Docking);

        execute(&mut app, first, [undock_from(station).into()]);
        run_until(&mut app, 1000, "the ship to undock", |app| {
            let is_done = is_idle(app, first);
            assert!(is_done || !is_idle(app, second));
            is_done
        });
        run_ticks(&mut app, 2);

        assert!(is_idle(&app, second));
    }

    #[test]
    fn ships_are_able_to_leave_destroyed_stations() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);
        let last_position = position_of(&app, ship);
        app.world_mut().entity_mut(station).despawn();

        execute(&mut app, ship, [undock_from(station).into(), wait(ship)]);
        assert_eq!(0.0, distance(&app, ship, last_position));
        run_until(&mut app, 1000, "the ship to undock", |app| {
            !is_executing::<Undock>(app, ship)
        });

        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
        assert!(app.world().get::<IsDocked>(ship).is_none());
        assert_eq!(1.0, get::<SimulationScale>(&app, ship).scale);
    }

    #[test]
    fn can_not_be_cancelled_while_active() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);
        execute(&mut app, ship, [undock_from(station).into(), wait(ship)]);

        cancel(&mut app, ship);
        assert_eq!(vec!["Undock", "AwaitingSignal"], planned_tasks(&app, ship));
    }

    #[test]
    fn docked_ships_undock_before_doing_anything_else() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);

        let sector = sector_of(&app, ship);
        let task = move_to(sector, Vec2::ZERO);
        assert_eq!(
            vec!["RequestAccess", "Undock", "MoveToPosition"],
            plan(&mut app, ship, task)
        );

        // It's going to be somewhere else at that point, so it needs to dock again.
        // Access to undock has already been granted in the meantime.
        let task = DockAtEntity {
            target: TypedEntity::Station(station.into()),
        };
        assert_eq!(
            vec![
                "Undock",
                "MoveToPosition",
                "MoveToEntity",
                "RequestAccess",
                "DockAtEntity"
            ],
            plan(&mut app, ship, task)
        );
    }
}
