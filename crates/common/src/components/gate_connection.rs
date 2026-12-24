use crate::components::Sector;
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
    pub fn calculate_curves_from_local_positions(
        from_sector: &Sector,
        from_pos: Vec2,
        to_sector: &Sector,
        to_pos: Vec2,
    ) -> (CubicCurve<Vec2>, CubicCurve<Vec2>) {
        let a = from_sector.world_pos + from_pos;
        let b = to_sector.world_pos + to_pos;

        Self::calculate_curves_from_global_positions(a, b)
    }

    pub fn calculate_curves_from_global_positions(
        a: Vec2,
        b: Vec2,
    ) -> (CubicCurve<Vec2>, CubicCurve<Vec2>) {
        let difference = a - b;
        let diff_rot = Vec2::new(-difference.y, difference.x) * 0.075;

        let a_curve = a - difference * 0.40 + diff_rot;
        let b_curve = b + difference * 0.40 - diff_rot;

        let ship_curve = Self::create_curve(a, a_curve, b_curve, b);
        let ship_curve_inverted = Self::create_curve(b, b_curve, a_curve, a);

        (ship_curve, ship_curve_inverted)
    }

    fn create_curve(a: Vec2, a_curve: Vec2, b_curve: Vec2, b: Vec2) -> CubicCurve<Vec2> {
        CubicBezier::new([[a, a_curve, b_curve, b]])
            .to_curve()
            .unwrap()
    }
}
