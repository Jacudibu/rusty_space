use bevy::app::{App, Startup, Update};
use bevy::color::palettes::css;
use bevy::math::{Vec2, Vec3};
use bevy::prelude::{
    AppGizmoBuilder, Entity, GizmoConfigGroup, GizmoConfigStore, Gizmos, IntoScheduleConfigs,
    Plugin, Query, Reflect, Res, ResMut, Srgba, Transform, With, in_state,
};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Gate, Sector};
use common::states::ApplicationState;
use player_input::{EntityIsSelected, WaypointHandleSystems, WaypointHandles};

pub struct ShipTaskGizmoPlugin;
impl Plugin for ShipTaskGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<SelectedShipTaskGizmos>();
        app.add_systems(Startup, configure);
        app.add_systems(
            Update,
            (draw_selected_ship_task, draw_waypoint_handles)
                .chain()
                .after(WaypointHandleSystems)
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct SelectedShipTaskGizmos;

const GIZMO_COLOR: Srgba = css::CORNFLOWER_BLUE;
const HANDLE_COLOR: Srgba = css::LIGHT_SKY_BLUE;
const ACTIVE_HANDLE_COLOR: Srgba = css::WHITE;

fn configure(mut config_store: ResMut<GizmoConfigStore>) {
    let (config, _) = config_store.config_mut::<SelectedShipTaskGizmos>();
    config.line.width = 4.0;
}

fn draw_selected_ship_task(
    mut gizmos: Gizmos<SelectedShipTaskGizmos>,
    selected_ships: Query<(Entity, &TaskQueue, &Transform), With<EntityIsSelected>>,
    waypoint_handles: Res<WaypointHandles>,
    all_transforms: Query<&Transform>,
    all_gates: Query<&Gate>,
    all_sectors: Query<&Sector>,
) {
    for (ship, task_queue, transform) in selected_ships.iter() {
        let mut current_position = transform.translation;

        let mut draw_task = |task: &TaskKind| {
            // The target might have been destroyed already, in which case there's nothing to draw
            if let Some(new_position) = draw_gizmos_for_task(
                &mut gizmos,
                &all_transforms,
                &all_gates,
                &all_sectors,
                current_position,
                task,
            ) {
                current_position = new_position;
            }
        };
        match waypoint_handles.changed_route(ship) {
            Some(tasks) => tasks.for_each(&mut draw_task),
            None => task_queue.kinds().for_each(&mut draw_task),
        }
    }
}

/// Draws an X for each of them. Circles would look like gates.
fn draw_waypoint_handles(
    mut gizmos: Gizmos<SelectedShipTaskGizmos>,
    waypoint_handles: Res<WaypointHandles>,
) {
    // From the center to two of the corners, the other two are on the opposite side.
    let corners = [Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0)]
        .map(|x| x.normalize() * waypoint_handles.radius());
    for handle in waypoint_handles.iter() {
        let color = match handle.is_active {
            true => ACTIVE_HANDLE_COLOR,
            false => HANDLE_COLOR,
        };
        for corner in corners {
            gizmos.line_2d(handle.position - corner, handle.position + corner, color);
        }
    }
}

/// Draws gizmos for the given task and returns the position the ship will have once the task is finished.
/// Returns [None] if the ship doesn't move or if the target doesn't exist anymore.
fn draw_gizmos_for_task(
    gizmos: &mut Gizmos<SelectedShipTaskGizmos>,
    all_transforms: &Query<&Transform>,
    all_gates: &Query<&Gate>,
    all_sectors: &Query<&Sector>,
    current_position: Vec3,
    task: &TaskKind,
) -> Option<Vec3> {
    let mut draw_line_to_entity = |entity: Entity| {
        let target_position = all_transforms.get(entity).ok()?.translation;
        gizmos.line(current_position, target_position, GIZMO_COLOR);
        Some(target_position)
    };

    match task {
        TaskKind::MoveToEntity { data } => draw_line_to_entity(data.target.into()),
        TaskKind::DockAtEntity { data } => draw_line_to_entity(data.target.into()),
        TaskKind::MoveToPosition { data } => {
            let sector = all_sectors.get(data.sector_position.sector.into()).ok()?;
            let target_position =
                (sector.world_pos + data.sector_position.local_position).extend(0.0);
            gizmos.line(current_position, target_position, GIZMO_COLOR);
            Some(target_position)
        }
        TaskKind::UseGate { data } => {
            let gate = all_gates.get(data.enter_gate.into()).ok()?;
            let sector_center = all_sectors.get(data.exit_sector.into()).ok()?.world_pos;
            let curve = &gate.transit_curve;
            gizmos.linestrip_2d(
                curve.iter_positions(10).map(|x| sector_center + x),
                GIZMO_COLOR,
            );
            Some((sector_center + curve.position(1.0)).extend(0.0))
        }
        // The ship doesn't move during these, so we just show what it's working on.
        TaskKind::MineAsteroid { data } => {
            draw_line_to_entity(data.target.into());
            None
        }
        TaskKind::HarvestGas { data } => {
            draw_line_to_entity(data.target.into());
            None
        }
        TaskKind::Construct { data } => {
            draw_line_to_entity(data.target.into());
            None
        }
        TaskKind::AwaitingSignal { .. }
        | TaskKind::ExchangeWares { .. }
        | TaskKind::MoveToSector { .. }
        | TaskKind::RequestAccess { .. }
        | TaskKind::Undock { .. } => None,
    }
}
