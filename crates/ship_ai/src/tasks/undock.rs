use crate::TaskKindExt;
use crate::task_lifecycle::TaskLifecycle;
use crate::tasks::dock_at_entity;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, MessageWriter, Query, Res, Rot2, Time, Visibility};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, Engine, IsDocked};
use common::constants;
use common::constants::BevyResult;
use common::events::send_signal_event::SendSignalEvent;
use common::simulation_transform::{SimulationScale, SimulationTransform};
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::Undock;
use std::f32::consts::FRAC_PI_2;

fn run(
    task: &ShipTask<Undock>,
    transform: &SimulationTransform,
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

    let ratio = start_position.distance_squared(transform.translation)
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
    visibilities: Query<'w, 's, &'static mut Visibility>,
    all_transforms: Query<'w, 's, &'static mut SimulationTransform>,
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
            &'static SimulationTransform,
            &'static mut SimulationScale,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    signal_writer: MessageWriter<'w, SendSignalEvent>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
}

impl TaskLifecycle for Undock {
    type CreationParams = ();
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = ();

    fn on_started(ship: ShipEntity, task: &mut Self, params: &mut StartParams) -> BevyResult {
        let task_queue = params.task_queues.get(ship.into())?;

        let origin = match params.all_transforms.get(task.from.into()) {
            Ok(transform) => transform.translation,
            // Whatever we were docked at doesn't exist anymore, but that shouldn't stop us from leaving
            Err(_) => params.all_transforms.get(ship.into())?.translation,
        };

        let all_transforms = params.all_transforms.as_readonly();
        let target_position = task_queue
            .queue
            .iter()
            .find_map(|x| x.task_target_position(&all_transforms));

        // Leave towards wherever we need to go next, or away from the center of the universe
        let direction = target_position.map_or(origin, |x| x - origin);
        let mut transform = params.all_transforms.get_mut(ship.into())?;
        transform.translation = origin;
        transform.rotation = Rot2::radians(direction.to_angle() - FRAC_PI_2);
        task.start_position = Some(origin);

        *params.visibilities.get_mut(ship.into())? = Visibility::Inherited;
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
            |(entity, task, transform, mut scale, engine, mut velocity)| {
                results.add(
                    entity,
                    run(
                        task,
                        transform,
                        &mut scale,
                        &mut velocity,
                        engine,
                        delta_seconds,
                    ),
                );
            },
        );

        results.into_sorted()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut CompletionParams) -> BevyResult {
        if let Ok(mut docking_bay) = params.docking_bays.get_mut(task.from.into()) {
            docking_bay.finish_undocking(ship, &mut params.signal_writer);
        }

        Ok(())
    }
}
