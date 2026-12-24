use crate::constants;
use bevy::prelude::{Resource, Vec2};
use hexx::{Hex, HexLayout, HexOrientation};

#[derive(Resource)]
pub struct MapLayout {
    pub hex_layout: HexLayout,
    pub hex_edge_vertices: [[Vec2; 2]; 6],
    /// Where space ends, see [Self::closest_position_within_sector].
    border: [[Vec2; 2]; 6],
}

impl Default for MapLayout {
    fn default() -> Self {
        let hex_layout = HexLayout {
            orientation: HexOrientation::Pointy,
            scale: Vec2::splat(constants::SECTOR_SIZE),
            ..Default::default()
        };

        let mut outline_layout = hex_layout.clone();
        outline_layout.scale *= constants::SECTOR_AREA_PERCENTAGE;

        let mut border_layout = hex_layout.clone();
        // Rounding errors would lead to positions which are already part of the next sector
        border_layout.scale *= 0.9999;

        MapLayout {
            hex_edge_vertices: outline_layout.all_edge_coordinates(Hex::ZERO),
            border: border_layout.all_edge_coordinates(Hex::ZERO),
            hex_layout,
        }
    }
}

impl MapLayout {
    /// Whether a local position is still within the borders of its sector.
    pub fn is_within_sector(&self, local_position: Vec2) -> bool {
        // There's no need to look at the corners for almost everything, which is a lot faster.
        const RADIUS: f32 = constants::SECTOR_INCIRCLE_RADIUS;
        if local_position.length_squared() < RADIUS * RADIUS {
            return true;
        }
        // Coordinates which aren't a number would be rounded to zero
        local_position.is_finite() && self.hex_layout.world_pos_to_hex(local_position) == Hex::ZERO
    }

    /// Returns the closest position on the border of the sector.
    /// Only makes sense for local positions which aren't [within the sector](Self::is_within_sector) anymore.
    pub fn closest_position_within_sector(&self, local_position: Vec2) -> Vec2 {
        let candidates = self
            .border
            .map(|[from, to]| closest_position_on_line(local_position, from, to));

        candidates.into_iter().fold(candidates[0], |closest, x| {
            if x.distance_squared(local_position) < closest.distance_squared(local_position) {
                x
            } else {
                closest
            }
        })
    }
}

fn closest_position_on_line(position: Vec2, from: Vec2, to: Vec2) -> Vec2 {
    let line = to - from;
    let progress = (position - from).dot(line) / line.length_squared();
    from + line * progress.clamp(0.0, 1.0)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::constants::SECTOR_SIZE;

    #[test]
    fn positions_outside_of_the_sector_are_moved_to_its_border() {
        let layout = MapLayout::default();

        for angle in 0..360 {
            let direction = Vec2::from_angle((angle as f32).to_radians());
            for distance in [SECTOR_SIZE + 1.0, SECTOR_SIZE * 1.5, SECTOR_SIZE * 100.0] {
                let position = direction * distance;
                assert!(!layout.is_within_sector(position));

                let closest = layout.closest_position_within_sector(position);
                assert!(layout.is_within_sector(closest), "{angle}, {distance}");
                assert!(!layout.is_within_sector(closest * 1.001));

                // There shouldn't be any other position that's closer to where we've been
                let distance = closest.distance(position);
                for other in 0..360 {
                    let other = Vec2::from_angle((other as f32).to_radians());
                    let other = closest + other;
                    if layout.is_within_sector(other) {
                        assert!(other.distance(position) > distance - 0.1);
                    }
                }
            }
        }
    }
}
