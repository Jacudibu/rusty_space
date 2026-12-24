use crate::types::entity_wrappers::GateEntity;
use bevy::prelude::{Component, CubicBezier, CubicCurve, CubicGenerator, Vec2};

/// A component to mark the entity representing the line between two gates.
#[derive(Component)]
#[component(immutable)]
pub struct GateConnection {
    pub from: GateEntity,
    pub to: GateEntity,
}

/// Marker Component to filter out connections in between gates which move
#[derive(Component)]
#[component(immutable)]
pub struct MovingGateConnection;

impl GateConnection {
    /// Creates the curve ships use to travel from one gate to the other one.
    /// It's exactly the same line for ships which are going in the other direction.
    ///
    /// Both positions need to be relative to the same point, and so is the result.
    pub fn calculate_curve(from: Vec2, to: Vec2) -> CubicCurve<Vec2> {
        let difference = from - to;
        let diff_rot = Vec2::new(-difference.y, difference.x) * 0.075;

        let from_curve = from - difference * 0.40 + diff_rot;
        let to_curve = to + difference * 0.40 - diff_rot;

        CubicBezier::new([[from, from_curve, to_curve, to]])
            .to_curve()
            .unwrap()
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn both_directions_use_the_same_line() {
        let from = Vec2::new(100.0, 50.0);
        let to = Vec2::new(-300.0, 200.0);
        let curve = GateConnection::calculate_curve(from, to);
        let other_direction = GateConnection::calculate_curve(to, from);

        assert_eq!(from, curve.position(0.0));
        assert_eq!(to, curve.position(1.0));
        for t in [0.0, 0.2, 0.5, 0.9, 1.0] {
            let distance = curve
                .position(t)
                .distance(other_direction.position(1.0 - t));
            assert!(distance < 0.001, "{distance}");
        }
    }
}
