use bevy::app::App;
use bevy::prelude::{
    Added, AppGizmoBuilder, Commands, Component, CubicCurve, Entity, GizmoConfigGroup, Gizmos,
    IntoScheduleConfigs, Plugin, Query, Reflect, Transform, Update, Vec2, Vec3, With,
};
use common::components::{Gate, GateConnection, MovingGateConnection};
use graphics::z_layers;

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

impl From<&CubicCurve<Vec2>> for GateConnectionLine {
    fn from(curve: &CubicCurve<Vec2>) -> Self {
        Self(
            curve
                .iter_positions(20)
                .map(|x| x.extend(z_layers::GATE_CONNECTION))
                .collect(),
        )
    }
}

fn add_lines_to_gate_connections(
    mut commands: Commands,
    new_connections: Query<(Entity, &GateConnection), Added<GateConnection>>,
    gates: Query<&Gate>,
) {
    for (entity, connection) in &new_connections {
        if let Ok(from) = gates.get(connection.from.into()) {
            commands
                .entity(entity)
                .insert(GateConnectionLine::from(&from.transit_curve));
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

        let (from_curve, _) = GateConnection::calculate_curves_from_global_positions(
            from_transform.translation.truncate(),
            to_transform.translation.truncate(),
        );

        *line = GateConnectionLine::from(&from_curve);
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct GateConnectionGizmos;

fn draw_gate_connections(
    mut gizmos: Gizmos<GateConnectionGizmos>,
    lines: Query<&GateConnectionLine>,
) {
    for line in &lines {
        // TODO: Only do this if the connection is visible
        gizmos.linestrip(line.0.iter().copied(), bevy::color::palettes::css::GREY);
    }
}
