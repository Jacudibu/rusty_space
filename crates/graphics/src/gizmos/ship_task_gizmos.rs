use bevy::app::{App, Startup, Update};
use bevy::color::palettes::css;
use bevy::math::{Vec2, Vec3};
use bevy::prelude::{
    AppGizmoBuilder, Entity, GizmoConfigGroup, GizmoConfigStore, Gizmos, IntoScheduleConfigs,
    Plugin, Query, Reflect, Res, ResMut, Srgba, Transform, Window, With, in_state,
};
use common::components::ship_behavior::ShipBehavior;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{GateExit, Sector, Ship};
use common::states::ApplicationState;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::ship_behaviors::FleetBehavior;
use player_input::{ClickSystems, EntityIsSelected, InSelectedFleet, WaypointHandles};
use std::f32::consts::FRAC_PI_3;

pub struct ShipTaskGizmoPlugin;
impl Plugin for ShipTaskGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<SelectedShipTaskGizmos>();
        app.add_systems(Startup, configure);
        app.add_systems(
            Update,
            (draw_selected_ship_task, draw_waypoint_handles)
                .chain()
                .after(ClickSystems::Waypoints)
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct SelectedShipTaskGizmos;

const GIZMO_COLOR: Srgba = css::CORNFLOWER_BLUE;
const ACTIVE_HANDLE_COLOR: Srgba = css::WHITE;
/// In physical pixels, because that's what Bevy uses for gizmos.
const LINE_WIDTH: f32 = 4.0;
/// In logical pixels, on every zoom level.
const HANDLE_RADIUS: f32 = 6.0;

fn configure(mut config_store: ResMut<GizmoConfigStore>) {
    let (config, _) = config_store.config_mut::<SelectedShipTaskGizmos>();
    config.line.width = LINE_WIDTH;
}

/// The ships of a fleet have the same destination, so it's enough to show the route of one that's already with the others.
#[allow(clippy::type_complexity)]
fn draw_selected_ship_task(
    mut gizmos: Gizmos<SelectedShipTaskGizmos>,
    selected_ships: Query<(Entity, &TaskQueue, &Transform), With<EntityIsSelected>>,
    fleet: Query<
        (
            &Ship,
            &ShipBehavior<FleetBehavior>,
            (Entity, &TaskQueue, &Transform),
        ),
        With<InSelectedFleet>,
    >,
    waypoint_handles: Res<WaypointHandles>,
    all_transforms: Query<&Transform>,
    gate_exits: Query<&GateExit>,
    all_sectors: Query<&Sector>,
) {
    let first_of_fleet = (fleet.iter())
        .filter(|(_, behavior, (_, queue, _))| {
            behavior.is_with_fleet && queue.active_task().is_some()
        })
        .min_by_key(|(ship, ..)| ship.id())
        .map(|(.., x)| x);
    for (ship, task_queue, transform) in selected_ships.iter().chain(first_of_fleet) {
        let mut current_position = transform.translation;

        let mut draw_task = |task: &TaskKind| {
            // The target might have been destroyed already, in which case there's nothing to draw
            if let Some(new_position) = draw_gizmos_for_task(
                &mut gizmos,
                &all_transforms,
                &gate_exits,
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

fn draw_waypoint_handles(
    mut gizmos: Gizmos<SelectedShipTaskGizmos>,
    waypoint_handles: Res<WaypointHandles>,
    windows: Query<&Window>,
) {
    let scale_factor = windows.iter().next().map_or(1.0, Window::scale_factor);
    let line_width = LINE_WIDTH / scale_factor * waypoint_handles.pixel_size();
    let radius = HANDLE_RADIUS * waypoint_handles.pixel_size();
    for handle in waypoint_handles.iter() {
        let color = match handle.is_active {
            true => ACTIVE_HANDLE_COLOR,
            false => GIZMO_COLOR,
        };
        draw_filled_hexagon(&mut gizmos, handle.position, radius, line_width, color);
    }
}

/// Gizmos can't be filled, so this uses enough lines to leave no gaps.
/// The advantage is that they are always drawn on top of the line to the waypoint.
fn draw_filled_hexagon(
    gizmos: &mut Gizmos<SelectedShipTaskGizmos>,
    center: Vec2,
    radius: f32,
    line_width: f32,
    color: Srgba,
) {
    // Three rectangles between opposite edges cover the entire hexagon. The edges are as long as the radius.
    let distance_to_edge = radius * 3.0_f32.sqrt() / 2.0;
    let lines = (radius / line_width).ceil().max(1.0) as u32;
    let gap = (radius - line_width).max(0.0) / (lines - 1).max(1) as f32;

    for direction in [0.0, 1.0, 2.0].map(|x| Vec2::from_angle(x * FRAC_PI_3)) {
        for line in 0..lines {
            let offset = (line as f32 - (lines - 1) as f32 / 2.0) * gap;
            let middle = center + direction.perp() * offset;
            let to_edge = direction * distance_to_edge;
            gizmos.line_2d(middle - to_edge, middle + to_edge, color);
        }
    }
}

/// Draws gizmos for the given task and returns the position the ship will have once the task is finished.
/// Returns [None] if the ship doesn't move or if the target doesn't exist anymore.
fn draw_gizmos_for_task(
    gizmos: &mut Gizmos<SelectedShipTaskGizmos>,
    all_transforms: &Query<&Transform>,
    gate_exits: &Query<&GateExit>,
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
        TaskKind::Attack { data } => draw_line_to_entity(data.target.into()),
        TaskKind::Follow { data } => draw_line_to_entity(data.target.into()),
        TaskKind::MoveToPosition { data } => {
            let sector = all_sectors.get(data.sector_position.sector.into()).ok()?;
            let target_position =
                (sector.world_pos + data.sector_position.local_position).extend(0.0);
            gizmos.line(current_position, target_position, GIZMO_COLOR);
            Some(target_position)
        }
        TaskKind::UseGate { data } => {
            let exit = gate_exits.get(data.enter_gate.into()).ok()?;
            let sector_center = all_sectors.get(data.exit_sector.into()).ok()?.world_pos;
            let curve = &exit.transit_curve;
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
        TaskKind::TransferItems { data } => {
            draw_line_to_entity(data.target.into());
            None
        }
        TaskKind::TugWreck { data } => {
            draw_line_to_entity(data.wreck.into());
            None
        }
        TaskKind::RecycleWreck { data } => {
            draw_line_to_entity(data.station.into());
            None
        }
        TaskKind::AwaitingSignal { .. }
        | TaskKind::DropCargo { .. }
        | TaskKind::ExchangeWares { .. }
        | TaskKind::MoveToSector { .. }
        | TaskKind::Repair { .. }
        | TaskKind::RequestAccess { .. }
        | TaskKind::Undock { .. } => None,
    }
}
