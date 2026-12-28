use crate::geometry;
use crate::simulation_time::Milliseconds;
use bevy::math::Vec2;

/// Just a big number to ensure the velocity vector is long enough to actually intersect with hexagon boundaries
const LARGE_VELOCITY_MULTIPLIER: f32 = 100000000.0;

/// Returns the position where an asteroid crosses the boundaries of its sector for the last time.
///
/// It's [None] if the asteroid is already outside and never comes back, or if it doesn't move.
pub fn find_asteroid_exit(
    local_hexagon_edges: [[Vec2; 2]; 6],
    local_position: Vec2,
    velocity: Vec2,
) -> Option<Vec2> {
    // Asteroids may start on top of an edge, or even slightly behind it.
    // So there might be two intersections, and the closer one is where they enter the sector.
    local_hexagon_edges
        .iter()
        .filter_map(|edge| {
            geometry::intersect_lines(
                local_position,
                local_position + velocity * LARGE_VELOCITY_MULTIPLIER,
                edge[0],
                edge[1],
            )
        })
        .max_by(|a, b| {
            a.distance_squared(local_position)
                .total_cmp(&b.distance_squared(local_position))
        })
}

/// Calculates the time until an asteroid will cross the boundaries of its sector.
/// That's 0 if it has already left.
///
/// ## Panics
/// If velocity is 0.
pub fn calculate_milliseconds_until_asteroid_leaves_hexagon(
    local_hexagon_edges: [[Vec2; 2]; 6],
    local_spawn_position: Vec2,
    velocity: Vec2,
) -> Milliseconds {
    debug_assert!(velocity.length_squared() > 0.0);

    let Some(exit) = find_asteroid_exit(local_hexagon_edges, local_spawn_position, velocity) else {
        return 0;
    };

    let seconds = exit.distance(local_spawn_position) / velocity.length();
    ((seconds * 1000.0) as Milliseconds).saturating_sub(1) // It should still be inside when the time is up
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::constants::{SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
    use crate::types::map_layout::MapLayout;
    use crate::types::sector_size::SectorSize;

    /// The distance between the center and an edge, a bit more precise than the one in [constants](crate::constants).
    const RADIUS: f32 = SECTOR_SIZE * SECTOR_AREA_PERCENTAGE * 0.8660254;

    fn lifetime(x: f32, velocity: f32) -> Milliseconds {
        calculate_milliseconds_until_asteroid_leaves_hexagon(
            MapLayout::default().edges_of(SectorSize::NORMAL),
            Vec2::new(x, 0.0),
            Vec2::new(velocity, 0.0),
        )
    }

    #[test]
    fn lifetime_ends_at_the_other_side_of_the_sector() {
        let way = RADIUS * 2.0;

        for velocity in [1.0, 20.0, 1000.0] {
            // They usually start slightly in front of the border or behind it
            for offset in [-5.0, -0.5, -0.01, 0.0, 0.01, 0.5, 5.0] {
                let expected = (way - offset) / velocity * 1000.0;
                let from_left = lifetime(-RADIUS + offset, velocity);
                let from_right = lifetime(RADIUS - offset, -velocity);

                assert!((from_left as f32 - expected).abs() < 3.0);
                assert!((from_right as f32 - expected).abs() < 3.0);
            }
        }
    }

    #[test]
    fn lifetime_is_never_negative() {
        for distance in [0.0, 0.0001, 0.01, 0.5, 0.99] {
            assert!(lifetime(RADIUS - distance, 1.0) < 1000);
        }
        for distance in [0.1, 1.0, 1000.0] {
            assert_eq!(0, lifetime(RADIUS + distance, 1.0));
        }
    }
}
