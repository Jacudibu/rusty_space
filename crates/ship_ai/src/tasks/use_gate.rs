use crate::task_lifecycle::TaskLifecycle;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, CubicCurve, Entity, Query, Res, Time, Vec2};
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
            CancelledTaskState::Active => params.enter_sector(ship, task),
            CancelledTaskState::Queued => Ok(()),
        }
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.enter_gate)
    }
}
