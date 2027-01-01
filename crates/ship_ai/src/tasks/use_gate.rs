use crate::task_lifecycle::TaskLifecycle;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, CubicCurve, Entity, Query, Res, Time, Vec2, With};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{GateExit, InSector, Sector, Ship};
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::types::entity_wrappers::ShipEntity;
use common::types::gate_traversal_state::GateTraversalState;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::UseGate;
use common::{constants, interpolation};

const GATE_ENTER_BLEND_THRESHOLD: f32 = 0.15;

#[inline]
fn blend_to_curve(
    origin: Vec2,
    position: &mut SectorPosition,
    progress: f32,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    let target = interpolation::smooth_step(GATE_ENTER_BLEND_THRESHOLD);
    let blend_factor = progress / GATE_ENTER_BLEND_THRESHOLD;
    // TODO: Contemplate caching curve.position(target) result in gate on spawn
    // Could fill a little bubble around the ship during the one tick where there isn't much motion... warp bubbles!
    position.local_position = origin.lerp(curve.position(target), blend_factor * blend_factor);

    TaskResult::Ongoing
}

#[inline]
fn traverse_curve(
    position: &mut SectorPosition,
    progress: f32,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    if progress <= 1.0 {
        let t = interpolation::smooth_step(progress);
        position.local_position = curve.position(t);

        TaskResult::Ongoing
    } else {
        TaskResult::Finished
    }
}

fn run(
    task: &mut ShipTask<UseGate>,
    delta_travel: f32,
    position: &mut SectorPosition,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    task.progress += delta_travel;

    match task.traversal_state {
        // This changes as soon as the task is started, which always happens before the first update.
        GateTraversalState::JustCreated => TaskResult::Ongoing,
        GateTraversalState::BlendingIntoMotion { origin } => {
            if task.progress < GATE_ENTER_BLEND_THRESHOLD {
                blend_to_curve(origin, position, task.progress, curve)
            } else {
                task.traversal_state = GateTraversalState::TraversingLine;
                traverse_curve(position, task.progress, curve)
            }
        }
        GateTraversalState::TraversingLine => traverse_curve(position, task.progress, curve),
    }
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    gate_exits: Query<'w, 's, &'static GateExit>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static mut ShipTask<UseGate>,
            &'static mut SectorPosition,
        ),
    >,
}

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    commands: Commands<'w, 's>,
    positions: Query<'w, 's, &'static mut SectorPosition>,
    sectors: Query<'w, 's, &'static Sector>,
}

#[derive(SystemParam)]
pub struct EnterSectorParams<'w, 's> {
    commands: Commands<'w, 's>,
    velocities: Query<'w, 's, &'static mut ShipVelocity>,
    in_sector: Query<'w, 's, (), With<InSector<Ship>>>,
    /// Ships which are about to be destroyed have already lost theirs.
    task_queues: Query<'w, 's, (), With<TaskQueue>>,
}

impl EnterSectorParams<'_, '_> {
    fn enter_sector(&mut self, ship: ShipEntity, task: &UseGate) -> BevyResult {
        self.commands
            .entity(ship.into())
            .insert(InSector::<Ship>::new(task.exit_sector));

        self.velocities.get_mut(ship.into())?.forward *= 0.5;

        Ok(())
    }
}

impl TaskLifecycle for UseGate {
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = EnterSectorParams<'static, 'static>;
    type CancellationParams = EnterSectorParams<'static, 'static>;

    /// From now on, the ship isn't inside any sector anymore. Its position is already relative to the next one though,
    /// so there's nothing left to convert once it arrives.
    fn on_started(ship: ShipEntity, task: &mut Self, params: &mut StartParams) -> BevyResult {
        let mut position = params.positions.get_mut(ship.into())?;
        let origin = position
            .relative_to(task.exit_sector, &params.sectors)
            .ok_or("The next sector doesn't exist")?;

        *position = SectorPosition::new(task.exit_sector, origin);
        task.traversal_state = GateTraversalState::BlendingIntoMotion { origin };
        params
            .commands
            .entity(ship.into())
            .remove::<InSector<Ship>>();

        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_travel = params.time.delta_secs() / constants::SECONDS_TO_TRAVEL_THROUGH_GATE;

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, mut task, mut position)| {
                let result = match params.gate_exits.get(task.enter_gate.into()) {
                    Ok(exit) => run(&mut task, delta_travel, &mut position, &exit.transit_curve),
                    Err(_) => TaskResult::Aborted,
                };
                results.add(entity, result);
            });

        results.into_vec()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut EnterSectorParams) -> BevyResult {
        params.enter_sector(ship, task)
    }

    /// Only happens if something went horribly wrong whilst we were inside the gate, as we can't really turn around.
    /// Still, ships always need to end up inside a sector.
    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut EnterSectorParams,
    ) -> BevyResult {
        match state {
            // We didn't even get to enter the gate
            CancelledTaskState::Active if params.in_sector.contains(ship.into()) => Ok(()),
            // It's gone together with everything that's still inside the gate
            CancelledTaskState::Active if !params.task_queues.contains(ship.into()) => Ok(()),
            CancelledTaskState::Active => params.enter_sector(ship, task),
            CancelledTaskState::Queued => Ok(()),
        }
    }

    fn target_position(&self, positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        positions.get(self.enter_gate.into()).ok().copied()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::App;
    use common::types::entity_wrappers::SectorEntity;

    /// Returns the task that's required to get from left to right.
    fn use_gate(universe: &ConnectedSectors) -> UseGate {
        UseGate::new(universe.gates().0.into(), universe.right_sector.into())
    }

    fn assert_is_inside_right_sector(universe: &ConnectedSectors) {
        let (app, ship) = (&universe.app, universe.ship);
        let sector = SectorEntity::from(universe.right_sector);
        assert_eq!(sector, get::<InSector<Ship>>(app, ship).sector());
        assert_eq!(sector, position_of(app, ship).sector);
    }

    #[test]
    fn travelling_ships_are_not_inside_any_sector() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        assert_eq!(universe.left_sector, sector_of(&universe.app, ship));

        let task = use_gate(&universe);
        execute(&mut universe.app, ship, [task.into()]);
        run_while_executing::<UseGate>(&mut universe.app, ship, |app| {
            assert!(app.world().get::<InSector<Ship>>(ship).is_none());
        });

        assert_is_inside_right_sector(&universe);
    }

    #[test]
    fn ships_leave_through_the_other_gate() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let (enter_gate, exit_gate) = universe.gates();
        let app = &universe.app;
        let enter_position = position_of(app, enter_gate);
        let exit_position = position_of(app, exit_gate);

        let task = use_gate(&universe);
        let app = &mut universe.app;
        *app.world_mut().get_mut(ship).unwrap() = enter_position;
        execute(app, ship, [task.into(), wait(ship)]);
        app.world_mut()
            .get_mut::<ShipVelocity>(ship)
            .unwrap()
            .forward = 10.0;

        assert!(distance(app, ship, exit_position) > 100.0);
        let ticks = run_until(app, 1000, "the ship to arrive", |app| {
            !is_executing::<UseGate>(app, ship)
        });

        let expected_ticks =
            constants::SECONDS_TO_TRAVEL_THROUGH_GATE * constants::TICKS_PER_SECOND as f32;
        assert!((ticks as f32 - expected_ticks).abs() <= 1.0);
        assert_eq!(5.0, get::<ShipVelocity>(app, ship).forward);
        let remaining_distance = distance(app, ship, exit_position);
        assert!(remaining_distance < 10.0, "Off by {remaining_distance}");
    }

    /// Everything is relative to a sector, so ships would end up somewhere else entirely if they'd mix them up.
    #[test]
    fn ships_do_not_jump_in_between_sectors() {
        fn global_position(app: &App, entity: Entity) -> Vec2 {
            let position = position_of(app, entity);
            let sector = get::<Sector>(app, position.sector.into());
            sector.world_pos + position.local_position
        }

        // Taking the way back makes sure that it's working in both directions.
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let (left_gate, right_gate) = universe.gates();
        let app = &mut universe.app;
        *app.world_mut().get_mut(ship).unwrap() = position_of(app, left_gate);
        let there = UseGate::new(left_gate.into(), universe.right_sector.into());
        let back = UseGate::new(right_gate.into(), universe.left_sector.into());

        let distance = global_position(app, left_gate).distance(global_position(app, right_gate));
        let max_distance_per_tick = distance * 0.1;
        for (task, exit_gate) in [(there, right_gate), (back, left_gate)] {
            let mut previous = global_position(app, ship);
            let mut check_distance = |app: &App| {
                let current = global_position(app, ship);
                let distance = previous.distance(current);
                assert!(distance < max_distance_per_tick, "{distance}");
                previous = current;
            };

            execute(app, ship, [task.into(), wait(ship)]);
            check_distance(app);
            while is_executing::<UseGate>(app, ship) {
                run_ticks(app, 1);
                check_distance(app);
            }

            let arrived_at = global_position(app, exit_gate);
            assert!(global_position(app, ship).distance(arrived_at) < 10.0);
            cancel(app, ship);
        }
    }

    #[test]
    fn can_not_be_cancelled_while_active() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let task = use_gate(&universe);
        execute(&mut universe.app, ship, [task.into(), wait(ship)]);

        cancel(&mut universe.app, ship);
        assert_eq!(
            vec!["UseGate", "AwaitingSignal"],
            planned_tasks(&universe.app, ship)
        );
    }

    #[test]
    fn ships_end_up_in_the_next_sector_if_the_gate_is_destroyed() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let task = use_gate(&universe);
        execute(&mut universe.app, ship, [task.into(), wait(ship)]);
        run_ticks(&mut universe.app, 5);

        let (enter_gate, _) = universe.gates();
        universe.app.world_mut().entity_mut(enter_gate).despawn();
        universe.app.update();

        assert!(is_idle(&universe.app, ship));
        assert_is_inside_right_sector(&universe);
    }

    #[test]
    fn cancelling_a_queued_task_does_not_move_the_ship() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let task = use_gate(&universe);
        execute(&mut universe.app, ship, [wait(ship), task.into()]);

        cancel(&mut universe.app, ship);

        assert!(is_idle(&universe.app, ship));
        assert_eq!(universe.left_sector, sector_of(&universe.app, ship));
    }
}
