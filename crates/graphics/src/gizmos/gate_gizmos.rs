use crate::z_layers;
use bevy::app::App;
use bevy::color::{Alpha, Srgba};
use bevy::math::FloatExt;
use bevy::prelude::{
    Added, AppGizmoBuilder, Commands, Component, Entity, GizmoConfigGroup, Gizmos,
    IntoScheduleConfigs, Plugin, Query, Reflect, Res, Transform, Update, Vec2, Vec3, With,
};
use common::components::{
    ClosedGate, Gate, GateConnection, MovingGateConnection, Sector, UnexploredGate,
};
use common::constants::SECTOR_INCIRCLE_RADIUS;
use common::types::entity_wrappers::GateEntity;
use common::types::map_layout::MapLayout;
use common::types::sector_position::SectorPosition;
use player_input::MapOverview;
use std::f32::consts::FRAC_PI_3;

pub struct GateGizmoPlugin;
impl Plugin for GateGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<GateConnectionGizmos>();
        app.add_systems(
            Update,
            (
                add_lines_to_gate_connections,
                update_moving_lines,
                draw_gate_connections,
                draw_unexplored_ways,
            )
                .chain(),
        );
    }
}

/// The line that's displayed in between two gates.
#[derive(Component)]
struct GateConnectionLine(Vec<Vec3>);

impl GateConnectionLine {
    /// Both positions need to be in global space.
    fn new(from: Vec2, to: Vec2) -> Self {
        let points = points_between(from, to).into_iter();
        Self(
            points
                .map(|x| x.extend(z_layers::GATE_CONNECTION))
                .collect(),
        )
    }
}

/// The distance between them is always about the same, so that every dashed line looks the same as well.
fn points_between(from: Vec2, to: Vec2) -> Vec<Vec2> {
    const DISTANCE: f32 = 35.0;
    // The next sector might be right behind the border, but there still needs to be a curve
    let segments = (from.distance(to) / DISTANCE).max(20.0) as usize;
    GateConnection::calculate_curve(from, to)
        .iter_positions(segments)
        .collect()
}

fn add_lines_to_gate_connections(
    mut commands: Commands,
    new_connections: Query<(Entity, &GateConnection), Added<GateConnection>>,
    gates: Query<&SectorPosition, With<Gate>>,
    sectors: Query<&Sector>,
) {
    for (entity, connection) in &new_connections {
        let global_position = |gate: GateEntity| {
            let position = gates.get(gate.into()).ok()?;
            let sector = sectors.get(position.sector.into()).ok()?;
            Some(sector.world_pos + position.local_position)
        };
        if let (Some(from), Some(to)) = (
            global_position(connection.from),
            global_position(connection.to),
        ) {
            commands
                .entity(entity)
                .insert(GateConnectionLine::new(from, to));
        }
    }
}

/// Uses the interpolated [Transform]s, as the lines wouldn't stay attached to moving gates otherwise.
fn update_moving_lines(
    mut connections: Query<(&GateConnection, &mut GateConnectionLine), With<MovingGateConnection>>,
    gate_transforms: Query<&Transform, With<Gate>>,
) {
    for (connection, mut line) in &mut connections {
        let Ok([from_transform, to_transform]) =
            gate_transforms.get_many([connection.from.into(), connection.to.into()])
        else {
            continue;
        };

        *line = GateConnectionLine::new(
            from_transform.translation.truncate(),
            to_transform.translation.truncate(),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct GateConnectionGizmos;

const COLOR: Srgba = bevy::color::palettes::css::GREY;

/// How far lines reach into the summary of a sector. There's enough space for them next to the text, and it's still obvious
/// which neighbors are connected.
const DISTANCE_INSIDE: f32 = 130.0;
/// How far the way through an unexplored gate is visible beyond the border of its sector.
const UNEXPLORED_DISTANCE: f32 = 450.0;

/// Positions outside of the sector are negative.
fn distance_to_border(sector: &Sector, position: Vec2) -> f32 {
    let local_position = position - sector.world_pos;
    // Opposite edges are parallel, so there are only three directions
    let directions = [0.0, FRAC_PI_3, 2.0 * FRAC_PI_3].map(Vec2::from_angle);
    let distance = directions.map(|x| x.dot(local_position).abs());
    let distance = distance.into_iter().fold(0.0, f32::max);
    SECTOR_INCIRCLE_RADIUS * sector.size.scale() - distance
}

fn alpha_next_to_border(distance: f32) -> f32 {
    (1.0 - distance / DISTANCE_INSIDE).clamp(0.0, 1.0)
}

fn draw_gate_connections(
    mut gizmos: Gizmos<GateConnectionGizmos>,
    lines: Query<(&GateConnection, &GateConnectionLine)>,
    closed_gates: Query<(), With<ClosedGate>>,
    overview: Res<MapOverview>,
    gates: Query<&SectorPosition, With<Gate>>,
    sectors: Query<&Sector>,
) {
    for (connection, line) in &lines {
        if overview.is_visible() {
            let sector_of = |gate: GateEntity| {
                let position = gates.get(gate.into()).ok()?;
                sectors.get(position.sector.into()).ok()
            };
            let ends = [connection.from, connection.to].map(sector_of);
            let points = line.0.iter().map(|point| {
                let distances = ends.iter().flatten();
                let distances = distances.map(|x| distance_to_border(x, point.truncate()));
                let distance = distances.fold(f32::NEG_INFINITY, f32::max);
                let alpha = 1.0.lerp(alpha_next_to_border(distance), overview.visibility());
                (*point, COLOR.with_alpha(alpha))
            });
            if closed_gates.contains(connection.from.into()) {
                let points: Vec<_> = points.collect();
                for [(start, color), (end, _)] in points.as_chunks().0 {
                    gizmos.line(*start, *end, *color);
                }
            } else {
                gizmos.linestrip_gradient(points);
            }
            continue;
        }
        // TODO: Only do this if the connection is visible
        if closed_gates.contains(connection.from.into()) {
            // Both of them are always opened at once
            for [start, end] in line.0.as_chunks().0 {
                gizmos.line(*start, *end, COLOR);
            }
        } else {
            gizmos.linestrip(line.0.iter().copied(), COLOR);
        }
    }
}

/// Looks like the way through a closed gate, but fades out before there's any other gate.
fn draw_unexplored_ways(
    mut gizmos: Gizmos<GateConnectionGizmos>,
    gates: Query<(&UnexploredGate, &Transform, &SectorPosition)>,
    map_layout: Res<MapLayout>,
    overview: Res<MapOverview>,
    sectors: Query<&Sector>,
) {
    /// The way would end in the center of the next sector, but nobody knows that much about it.
    const VISIBLE_DASHES: usize = 6;
    for (gate, transform, position) in &gates {
        let start = transform.translation.truncate();
        let end = map_layout.to_global_position(gate.leads_to_position);
        let points = points_between(start, end);
        // The gate itself isn't visible in the overview, so the way needs to start at the border instead
        let sector = sectors.get(position.sector.into()).ok();
        let sector = sector.filter(|_| overview.is_visible());
        for (i, [start, end]) in points.as_chunks().0.iter().enumerate() {
            let mut alpha = (1.0 - i as f32 / VISIBLE_DASHES as f32).max(0.0);
            if let Some(sector) = sector {
                let distance = distance_to_border(sector, *start);
                let fades_out = (1.0 + distance / UNEXPLORED_DISTANCE).clamp(0.0, 1.0);
                let in_overview = alpha_next_to_border(distance) * fades_out;
                alpha = alpha.lerp(in_overview, overview.visibility());
            }
            if alpha == 0.0 {
                continue;
            }
            gizmos.line_2d(*start, *end, COLOR.with_alpha(alpha));
        }
    }
}
