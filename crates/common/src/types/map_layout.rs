use crate::constants;
use crate::types::sector_size::SectorSize;
use bevy::prelude::{Resource, Vec2};
use hexx::{Hex, HexLayout, HexOrientation};

/// Every sector is in the center of a hexagon, which is exactly as large as a sector with a
/// [normal size](SectorSize::NORMAL). Larger ones also cover parts of the hexagons around it.
#[derive(Resource)]
pub struct MapLayout {
    pub hex_layout: HexLayout,
    /// What the edges of a sector with a normal size look like.
    edges: [[Vec2; 2]; 6],
    /// Where space ends in a sector with a normal size, see [Self::closest_position_within_sector].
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
            edges: outline_layout.all_edge_coordinates(Hex::ZERO),
            border: border_layout.all_edge_coordinates(Hex::ZERO),
            hex_layout,
        }
    }
}

impl MapLayout {
    /// The outline of a sector, relative to its center. Asteroids disappear once they are beyond that.
    pub fn edges_of(&self, size: SectorSize) -> [[Vec2; 2]; 6] {
        self.edges.map(|edge| edge.map(|x| x * size.scale()))
    }

    /// Whether a local position is still within the borders of a sector with this size.
    pub fn is_within_sector(&self, size: SectorSize, local_position: Vec2) -> bool {
        // There's no need to look at the corners for almost everything, which is a lot faster.
        const RADIUS: f32 = constants::SECTOR_INCIRCLE_RADIUS;
        let position = local_position / size.scale();
        if position.length_squared() < RADIUS * RADIUS {
            return true;
        }
        // Coordinates which aren't a number would be rounded to zero
        position.is_finite() && self.hex_layout.world_pos_to_hex(position) == Hex::ZERO
    }

    /// Returns the closest position on the border of a sector with this size.
    /// Only makes sense for local positions which aren't [within the sector](Self::is_within_sector) anymore.
    pub fn closest_position_within_sector(&self, size: SectorSize, local_position: Vec2) -> Vec2 {
        let position = local_position / size.scale();
        let candidates = self
            .border
            .map(|[from, to]| closest_position_on_line(position, from, to));

        let closest = candidates.into_iter().fold(candidates[0], |closest, x| {
            if x.distance_squared(position) < closest.distance_squared(position) {
                x
            } else {
                closest
            }
        });
        closest * size.scale()
    }

    /// Finds the sector at a position on the map, together with the local position inside of it.
    ///
    /// Needs to know how large every sector is, or that there's none with these coordinates.
    pub fn sector_at(
        &self,
        world_position: Vec2,
        size_of: impl Fn(Hex) -> Option<SectorSize>,
    ) -> Option<(Hex, Vec2)> {
        // Even the largest ones never cover anything that's more than two hexagons away
        let mut candidates = self.hex_layout.world_pos_to_hex(world_position).range(2);
        candidates.find_map(|coordinate| {
            let local_position = world_position - self.hex_layout.hex_to_world_pos(coordinate);
            let is_inside = self.is_within_sector(size_of(coordinate)?, local_position);
            is_inside.then_some((coordinate, local_position))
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
    use rstest::rstest;

    #[rstest]
    #[case::smallest(SectorSize::SMALLEST)]
    #[case::normal(SectorSize::NORMAL)]
    #[case::largest(SectorSize::LARGEST)]
    fn positions_outside_of_the_sector_are_moved_to_its_border(#[case] size: SectorSize) {
        let layout = MapLayout::default();
        let radius = SECTOR_SIZE * size.scale();

        for angle in 0..360 {
            let direction = Vec2::from_angle((angle as f32).to_radians());
            for distance in [radius + 1.0, radius * 1.5, radius * 100.0] {
                let position = direction * distance;
                assert!(!layout.is_within_sector(size, position));

                let closest = layout.closest_position_within_sector(size, position);
                assert!(
                    layout.is_within_sector(size, closest),
                    "{angle}, {distance}"
                );
                assert!(!layout.is_within_sector(size, closest * 1.001));

                // There shouldn't be any other position that's closer to where we've been
                let distance = closest.distance(position);
                for other in 0..360 {
                    let other = Vec2::from_angle((other as f32).to_radians());
                    let other = closest + other;
                    if layout.is_within_sector(size, other) {
                        assert!(other.distance(position) > distance - 0.1);
                    }
                }
            }
        }
    }

    #[test]
    fn outlines_are_slightly_within_the_border() {
        let layout = MapLayout::default();
        for size in SectorSize::PERCENTAGES.map(SectorSize::from_percentage) {
            for [corner, _] in layout.edges_of(size) {
                assert!(layout.is_within_sector(size, corner));
                assert!(!layout.is_within_sector(size, corner * 1.02));
            }
        }
    }

    /// The first sector is as large as possible, the one to its right is normal, and the last one is small.
    #[rstest]
    #[case::center_of_the_large_one(0.0, Some(0))]
    #[case::still_in_the_large_one(1.9, Some(0))]
    #[case::next_to_the_large_one(2.1, None)]
    #[case::left_side_of_the_normal_one(3.1, Some(2))]
    #[case::right_side_of_the_normal_one(4.9, Some(2))]
    #[case::between_two_sectors(5.1, None)]
    #[case::small_one(5.3, Some(3))]
    #[case::next_to_the_small_one(6.8, None)]
    #[case::empty_space(-2.1, None)]
    fn sectors_are_found_at_their_position(#[case] x: f32, #[case] expected: Option<i32>) {
        /// The distance from the center of a normal sector to its right edge.
        const RADIUS: f32 = SECTOR_SIZE * 0.8660254;
        let layout = MapLayout::default();
        let size_of = |sector: Hex| match (sector.x, sector.y) {
            (0, 0) => Some(SectorSize::LARGEST),
            (2, 0) => Some(SectorSize::NORMAL),
            (3, 0) => Some(SectorSize::SMALLEST),
            _ => None,
        };

        let position = Vec2::new(x * RADIUS, 0.0);
        let result = layout.sector_at(position, size_of);
        assert_eq!(expected, result.map(|(sector, _)| sector.x));
        if let Some((sector, local_position)) = result {
            let center = layout.hex_layout.hex_to_world_pos(sector);
            assert!((center + local_position).distance(position) < 0.01);
        }
    }
}
