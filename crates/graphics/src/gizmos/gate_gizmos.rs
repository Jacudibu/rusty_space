use crate::z_layers;
use bevy::app::App;
use bevy::color::Srgba;
use bevy::prelude::{
    Added, AppGizmoBuilder, Commands, Component, Entity, GizmoConfigGroup, Gizmos,
    IntoScheduleConfigs, Plugin, Query, Reflect, Transform, Update, Vec2, Vec3, With,
};
use common::components::{ClosedGate, Gate, GateConnection, MovingGateConnection, Sector};
use common::types::entity_wrappers::GateEntity;
use common::types::sector_position::SectorPosition;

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
        Self(
            GateConnection::calculate_curve(from, to)
                .iter_positions(20)
                .map(|x| x.extend(z_layers::GATE_CONNECTION))
                .collect(),
        )
    }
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

fn draw_gate_connections(
    mut gizmos: Gizmos<GateConnectionGizmos>,
    lines: Query<(&GateConnection, &GateConnectionLine)>,
    closed_gates: Query<(), With<ClosedGate>>,
) {
    const COLOR: Srgba = bevy::color::palettes::css::GREY;
    for (connection, line) in &lines {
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
