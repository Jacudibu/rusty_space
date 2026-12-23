use bevy::prelude::{Query, With, warn_once};
use common::components::{Gate, GateConnection, MovingGateConnection};
use common::simulation_transform::SimulationTransform;

/// Ships travel along these curves, so they need to be updated whenever the gates move.
pub fn update_transit_curves(
    connections: Query<&GateConnection, With<MovingGateConnection>>,
    mut gates: Query<(&mut Gate, &SimulationTransform)>,
) {
    for connection in connections.iter() {
        let Ok([(mut from_gate, from_transform), (mut to_gate, to_transform)]) =
            gates.get_many_mut([connection.from.into(), connection.to.into()])
        else {
            warn_once!("There's a gate connection without gates!");
            continue;
        };

        let (from_curve, to_curve) = GateConnection::calculate_curves_from_global_positions(
            from_transform.translation,
            to_transform.translation,
        );

        from_gate.transit_curve = from_curve;
        to_gate.transit_curve = to_curve;
    }
}
