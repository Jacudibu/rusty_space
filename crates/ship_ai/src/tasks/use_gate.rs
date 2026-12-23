use crate::task_lifecycle::TaskLifecycle;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, CubicCurve, Entity, Query, Res, Time, Vec2, With};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{Gate, InSector, Sector};
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::ShipEntity;
use common::types::gate_traversal_state::GateTraversalState;
use common::types::ship_tasks::UseGate;
use common::{constants, interpolation};

const GATE_ENTER_BLEND_THRESHOLD: f32 = 0.15;

#[inline]
fn blend_to_curve(
    origin: Vec2,
    transform: &mut SimulationTransform,
    progress: f32,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    let target = interpolation::smooth_step(GATE_ENTER_BLEND_THRESHOLD);
    let blend_factor = progress / GATE_ENTER_BLEND_THRESHOLD;
    // TODO: Contemplate caching curve.position(target) result in gate on spawn
    // Could fill a little bubble around the ship during the one tick where there isn't much motion... warp bubbles!
    transform.translation = origin.lerp(curve.position(target), blend_factor * blend_factor);

    TaskResult::Ongoing
}

#[inline]
fn traverse_curve(
    transform: &mut SimulationTransform,
    progress: f32,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    if progress <= 1.0 {
        let t = interpolation::smooth_step(progress);
        transform.translation = curve.position(t);

        TaskResult::Ongoing
    } else {
        TaskResult::Finished
    }
}

fn run(
    task: &mut ShipTask<UseGate>,
    delta_travel: f32,
    transform: &mut SimulationTransform,
    curve: &CubicCurve<Vec2>,
) -> TaskResult {
    task.progress += delta_travel;

    match task.traversal_state {
        GateTraversalState::JustCreated => {
            task.traversal_state = GateTraversalState::BlendingIntoMotion {
                origin: transform.translation,
            };

            blend_to_curve(transform.translation, transform, task.progress, curve)
        }
        GateTraversalState::BlendingIntoMotion { origin } => {
            if task.progress < GATE_ENTER_BLEND_THRESHOLD {
                blend_to_curve(origin, transform, task.progress, curve)
            } else {
                task.traversal_state = GateTraversalState::TraversingLine;
                traverse_curve(transform, task.progress, curve)
            }
        }
        GateTraversalState::TraversingLine => traverse_curve(transform, task.progress, curve),
    }
}

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    commands: Commands<'w, 's>,
    in_sector: Query<'w, 's, &'static InSector>,
    all_sectors: Query<'w, 's, &'static mut Sector>,
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    gates: Query<'w, 's, &'static Gate>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static mut ShipTask<UseGate>,
            &'static mut SimulationTransform,
        ),
    >,
}

#[derive(SystemParam)]
pub struct EnterSectorParams<'w, 's> {
    commands: Commands<'w, 's>,
    velocities: Query<'w, 's, &'static mut ShipVelocity>,
    all_sectors: Query<'w, 's, &'static mut Sector>,
    in_sector: Query<'w, 's, (), With<InSector>>,
}

impl EnterSectorParams<'_, '_> {
    fn enter_sector(&mut self, ship: ShipEntity, task: &UseGate) -> BevyResult {
        self.all_sectors.get_mut(task.exit_sector.into())?.add_ship(
            &mut self.commands,
            task.exit_sector,
            ship,
        );

        self.velocities.get_mut(ship.into())?.forward *= 0.5;

        Ok(())
    }
}

impl TaskLifecycle for UseGate {
    type CreationParams = ();
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = EnterSectorParams<'static, 'static>;
    type CancellationParams = EnterSectorParams<'static, 'static>;

    fn on_started(ship: ShipEntity, _task: &mut Self, params: &mut StartParams) -> BevyResult {
        let in_sector = params.in_sector.get(ship.into())?;

        params
            .all_sectors
            .get_mut(in_sector.get().into())?
            .remove_ship(&mut params.commands, ship);

        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_travel = params.time.delta_secs() / constants::SECONDS_TO_TRAVEL_THROUGH_GATE;

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, mut task, mut transform)| {
                let result = match params.gates.get(task.enter_gate.into()) {
                    Ok(gate) => run(&mut task, delta_travel, &mut transform, &gate.transit_curve),
                    Err(_) => TaskResult::Aborted,
                };
                results.add(entity, result);
            });

        results.into_sorted()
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
            CancelledTaskState::Active => params.enter_sector(ship, task),
            CancelledTaskState::Queued => Ok(()),
        }
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.enter_gate)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;

    /// Returns the task that's required to get from left to right.
    fn use_gate(universe: &ConnectedSectors) -> UseGate {
        UseGate::new(universe.gates().0.into(), universe.right_sector.into())
    }

    fn is_registered(universe: &ConnectedSectors, sector: Entity) -> bool {
        get::<Sector>(&universe.app, sector)
            .ships
            .contains(&ShipEntity::from(universe.ship))
    }

    fn assert_is_inside_right_sector(universe: &ConnectedSectors) {
        assert_eq!(
            universe.right_sector,
            sector_of(&universe.app, universe.ship)
        );
        assert!(is_registered(universe, universe.right_sector));
        assert!(!is_registered(universe, universe.left_sector));
    }

    #[test]
    fn travelling_ships_are_not_inside_any_sector() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        assert!(is_registered(&universe, universe.left_sector));

        let task = use_gate(&universe);
        execute(&mut universe.app, ship, [task.into()]);
        let (left_sector, right_sector) = (universe.left_sector, universe.right_sector);
        run_while_executing::<UseGate>(&mut universe.app, ship, |app| {
            assert!(app.world().get::<InSector>(ship).is_none());
            assert!(get::<Sector>(app, left_sector).ships.is_empty());
            assert!(get::<Sector>(app, right_sector).ships.is_empty());
        });

        assert_is_inside_right_sector(&universe);
    }

    #[test]
    fn ships_leave_through_the_other_gate() {
        let mut universe = ConnectedSectors::new();
        let ship = universe.ship;
        let (enter_gate, exit_gate) = universe.gates();
        let app = &universe.app;
        let enter_position = get::<SimulationTransform>(app, enter_gate).translation;
        let exit_position = get::<SimulationTransform>(app, exit_gate).translation;

        let task = use_gate(&universe);
        let app = &mut universe.app;
        app.world_mut()
            .get_mut::<SimulationTransform>(ship)
            .unwrap()
            .translation = enter_position;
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
        assert!(is_registered(&universe, universe.left_sector));
        assert!(!is_registered(&universe, universe.right_sector));
    }
}
