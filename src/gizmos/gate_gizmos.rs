use bevy::app::App;
use bevy::prelude::{
    AppGizmoBuilder, GizmoConfigGroup, Gizmos, IntoScheduleConfigs, Plugin, Query, Reflect,
    Transform, Update, With,
};
use common::components::{Gate, GateConnection, MovingGateConnection};

pub struct GateGizmoPlugin;
impl Plugin for GateGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<GateConnectionGizmos>();
        app.add_systems(
            Update,
            (update_render_positions, draw_gate_connections).chain(),
        );
    }
}

/// Uses the interpolated [Transform]s, as the lines wouldn't stay attached to moving gates otherwise.
fn update_render_positions(
    mut connections: Query<&mut GateConnection, With<MovingGateConnection>>,
    gate_transforms: Query<&Transform, With<Gate>>,
) {
    for mut connection in connections.iter_mut() {
        let Ok([from_transform, to_transform]) =
            gate_transforms.get_many([connection.from.into(), connection.to.into()])
        else {
            continue;
        };

        let (from_curve, _) = GateConnection::calculate_curves_from_global_positions(
            from_transform.translation.truncate(),
            to_transform.translation.truncate(),
        );

        connection.render_positions = GateConnection::calculate_render_positions(&from_curve);
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct GateConnectionGizmos;

fn draw_gate_connections(
    mut gizmos: Gizmos<GateConnectionGizmos>,
    gate_connections: Query<&GateConnection>,
) {
    for connection in gate_connections.iter() {
        // TODO: Only do this if the connection is visible
        gizmos.linestrip(
            connection.render_positions.iter().copied(),
            bevy::color::palettes::css::GREY,
        );
    }
}
