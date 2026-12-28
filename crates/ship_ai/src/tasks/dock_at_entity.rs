use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_to_entity::{MovementTarget, move_ship};
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::math::FloatPow;
use bevy::prelude::{Commands, Entity, FloatExt, MessageWriter, Query, Res, Time, With};
use common::commands::SendSignalCommand;
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{DockingBay, Engine, IsDocked, Rotation, Sector, SimulationScale};
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::DockAtEntity;

pub fn scale_based_on_docking_distance(scale: &mut SimulationScale, ratio: f32) {
    if ratio < 0.5 {
        scale.scale = 1.0.lerp(0.0, (1.0 - ratio * 2.0).cubed());
    } else {
        scale.scale = 1.0;
    }
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    sectors: Query<'w, 's, &'static Sector>,
    all_positions: Query<'w, 's, &'static SectorPosition>,
    docking_bays: Query<'w, 's, (), With<DockingBay>>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<DockAtEntity>,
            &'static SectorPosition,
            &'static Rotation,
            &'static Engine,
            &'static mut ShipVelocity,
            &'static mut SimulationScale,
        ),
    >,
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    commands: Commands<'w, 's>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    signal_writer: MessageWriter<'w, SendSignalCommand>,
}

#[derive(SystemParam)]
pub struct CancellationParams<'w, 's> {
    scales: Query<'w, 's, &'static mut SimulationScale>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    signal_writer: MessageWriter<'w, SendSignalCommand>,
}

impl TaskLifecycle for DockAtEntity {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = CancellationParams<'static, 'static>;

    // TODO: Technically, this could be cancelled: Just insert undock with inverted starting progress

    fn check(
        &self,
        _ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find_docking_bay(self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.dock_at(self.target)
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, position, rotation, engine, mut velocity, mut scale)| {
                let Some(target_position) = params
                    .all_positions
                    .get(task.target.into())
                    .ok()
                    // Gates don't need one anymore once they are open
                    .filter(|_| params.docking_bays.contains(task.target.into()))
                    .and_then(|x| x.relative_to(position.sector, &params.sectors))
                else {
                    results.add(entity, TaskResult::Aborted);
                    return;
                };

                let result = move_ship(
                    position,
                    rotation,
                    MovementTarget::stop_at(target_position),
                    engine,
                    &mut velocity,
                    delta_seconds,
                );

                if result == TaskResult::Finished {
                    scale.scale = 0.0;
                } else {
                    let ratio = target_position.distance_squared(position.local_position)
                        / constants::DOCKING_DISTANCE_TO_STATION_SQUARED;
                    scale_based_on_docking_distance(&mut scale, ratio);
                }

                results.add(entity, result);
            },
        );

        results.into_vec()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut CompletionParams) -> BevyResult {
        let mut docking_bay = params.docking_bays.get_mut(task.target.into())?;
        docking_bay.finish_docking(ship, &mut params.signal_writer);

        params
            .commands
            .entity(ship.into())
            .insert(IsDocked::new(task.target));

        Ok(())
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut CancellationParams,
    ) -> BevyResult {
        if state == CancelledTaskState::Queued {
            // We don't have access yet
            return Ok(());
        }

        if let Ok(mut docking_bay) = params.docking_bays.get_mut(task.target.into()) {
            docking_bay.cancel_access(ship, &mut params.signal_writer);
        }
        params.scales.get_mut(ship.into())?.scale = 1.0;

        Ok(())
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
    use common::types::ship_tasks::RequestAccessGoal;

    fn dock_at(station: Entity) -> DockAtEntity {
        DockAtEntity {
            target: TypedEntity::Station(station.into()),
        }
    }

    fn scale(app: &App, ship: Entity) -> f32 {
        get::<SimulationScale>(app, ship).scale
    }

    #[test]
    fn creation_adds_everything_that_is_necessary_to_dock() {
        let (mut app, station, [ship]) = create_app_with_station();

        assert_eq!(
            vec!["MoveToEntity", "RequestAccess", "DockAtEntity"],
            plan(&mut app, ship, dock_at(station))
        );
    }

    #[test]
    fn creation_does_nothing_if_already_docked() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);

        assert!(plan(&mut app, ship, dock_at(station)).is_empty());
        assert!(app.world().get::<IsDocked>(ship).is_some());
    }

    #[test]
    fn creation_fails_if_the_target_does_not_exist() {
        let (mut app, station, [ship]) = create_app_with_station();
        app.world_mut().entity_mut(station).despawn();

        assert!(plan(&mut app, ship, dock_at(station)).is_empty());
    }

    #[test]
    fn ships_vanish_inside_the_station() {
        let (mut app, station, [ship]) = create_app_with_station();
        execute(&mut app, ship, [dock_at(station).into()]);

        let mut previous_scale = 1.0;
        run_while_executing::<DockAtEntity>(&mut app, ship, |app| {
            assert!(app.world().get::<IsDocked>(ship).is_none());
            assert!(scale(app, ship) <= previous_scale);
            previous_scale = scale(app, ship);
        });

        assert!(is_idle(&app, ship));
        assert_eq!(0.0, scale(&app, ship));
        assert_eq!(0.0, get::<ShipVelocity>(&app, ship).forward);
        assert!(get::<IsDocked>(&app, ship).at == TypedEntity::Station(station.into()));
        assert!(
            get::<DockingBay>(&app, station)
                .docked()
                .contains(&ShipEntity::from(ship))
        );
    }

    #[test]
    fn completion_makes_room_for_the_next_ship() {
        let goal = RequestAccessGoal::Docking;
        let (mut app, station, [first, second]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        assert!(request_access(&mut app, first, station, goal));
        wait_for_access(&mut app, second, station, goal);

        execute(&mut app, first, [dock_at(station).into()]);
        run_until(&mut app, 1000, "the ship to dock", |app| {
            let is_docked = app.world().get::<IsDocked>(first).is_some();
            assert!(is_docked || !is_idle(app, second));
            is_docked
        });
        run_ticks(&mut app, 2);

        assert!(is_idle(&app, second));
    }

    #[test]
    fn can_not_be_cancelled_while_active() {
        let (mut app, station, [ship]) = create_app_with_station();
        execute(&mut app, ship, [dock_at(station).into(), wait(ship)]);

        cancel(&mut app, ship);
        assert_eq!(
            vec!["DockAtEntity", "AwaitingSignal"],
            planned_tasks(&app, ship)
        );
    }

    #[test]
    fn aborting_reverts_everything() {
        let goal = RequestAccessGoal::Docking;
        let (mut app, station, [first, second]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        assert!(request_access(&mut app, first, station, goal));
        wait_for_access(&mut app, second, station, goal);
        execute(&mut app, first, [dock_at(station).into()]);
        run_until(&mut app, 1000, "the ship to shrink", |app| {
            scale(app, first) < 0.9
        });

        abort(&mut app, first);
        run_ticks(&mut app, 2);

        assert!(is_idle(&app, first));
        assert_eq!(1.0, scale(&app, first));
        assert!(app.world().get::<IsDocked>(first).is_none());
        assert!(is_idle(&app, second), "It should have been its turn");
    }

    #[test]
    fn aborts_if_the_target_is_destroyed() {
        let (mut app, station, [ship]) = create_app_with_station();
        execute(&mut app, ship, [dock_at(station).into(), wait(ship)]);
        run_until(&mut app, 1000, "the ship to shrink", |app| {
            scale(app, ship) < 0.9
        });

        app.world_mut().entity_mut(station).despawn();
        app.update();

        assert!(is_idle(&app, ship));
        assert_eq!(1.0, scale(&app, ship));
    }
}
