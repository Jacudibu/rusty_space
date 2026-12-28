use crate::sectors::SectorPlan;
use crate::{MapGenerator, ORBITS};
use bevy::prelude::Vec2;
use common::components::SelectableEntity;
use common::constants::{MINIMUM_DISTANCE_BETWEEN_STATIONS, SECTOR_INCIRCLE_RADIUS};
use common::types::local_hex_position::LocalHexPosition;
use common::types::polar_coordinates::PolarCoordinates;
use hexx::Hex;

/// The closest station to the generator, which is in the center of every sector without a star.
const INNER_CIRCLE: f32 = 200.0;
/// The space that's left in between the gates and next to them.
const OUTER_CIRCLE: f32 = 400.0;

impl MapGenerator<'_> {
    /// Where to build the first stations in this sector, starting with the best position. All of them can be used at once.
    ///
    /// They keep the same distance to everything else that's required for the stations of players. In a star system, they
    /// are on the same orbits as everything else, so it stays like that.
    pub fn free_positions(&self, sector: Hex) -> Vec<LocalHexPosition> {
        let gates = self.gates_of(sector).into_iter();
        let mut obstacles: Vec<_> = gates
            .map(|x| (x.position.local_position, SelectableEntity::Gate))
            .collect();
        let candidates = match self.plan(sector) {
            SectorPlan::Empty | SectorPlan::AsteroidField(_) => {
                obstacles.push((Vec2::ZERO, SelectableEntity::Generator));
                // There's a bit of space in between as long as there are just a few of them
                let inner_circle = [45, 135, 225, 315, 0, 90, 180, 270];
                let inner_circle = inner_circle.map(|x| position(INNER_CIRCLE, x as f32));
                let mut candidates = inner_circle.to_vec();
                candidates.extend(circle(OUTER_CIRCLE, 0.0));
                candidates
            }
            SectorPlan::StarSystem(system) => {
                obstacles.extend(system.obstacles());
                let first = system.free_position;
                let first_angle = PolarCoordinates::from_cartesian(&first).angle;
                let mut candidates = vec![first];
                candidates.extend(circle(ORBITS[1], first_angle));
                candidates.extend(circle(ORBITS[0], first_angle));
                candidates.extend(circle(ORBITS[2], first_angle));
                candidates
            }
        };

        let mut result = Vec::new();
        for candidate in candidates {
            let is_free = obstacles.iter().all(|(obstacle, kind)| {
                candidate.distance(*obstacle) >= MINIMUM_DISTANCE_BETWEEN_STATIONS + kind.radius()
            });
            if is_free
                && candidate.length() + MINIMUM_DISTANCE_BETWEEN_STATIONS <= SECTOR_INCIRCLE_RADIUS
            {
                obstacles.push((candidate, SelectableEntity::Station));
                result.push(LocalHexPosition::new(sector, candidate));
            }
        }
        result
    }
}

fn circle(radius: f32, first_angle: f32) -> impl Iterator<Item = Vec2> {
    (0..360)
        .step_by(5)
        .map(move |x| position(radius, first_angle + x as f32))
}

fn position(radius: f32, angle: f32) -> Vec2 {
    PolarCoordinates::new(radius, angle).to_cartesian()
}
