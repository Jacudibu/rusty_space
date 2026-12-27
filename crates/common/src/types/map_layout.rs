use crate::constants;
use crate::types::map_position::MapPosition;
use crate::types::sector_size::SectorSize;
use bevy::prelude::{Resource, Vec2};
use hexx::{Hex, HexLayout, HexOrientation};

/// Knows the shape of all sectors, and where they are in global space.
#[derive(Resource)]
pub struct MapLayout {
    /// Every hexagon is exactly as large as a sector with a [normal size](SectorSize::NORMAL). That doesn't mean that
    /// there's a sector in the center of each of them, use their [MapPosition] to find out where they are.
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
    /// Turns the center of a sector into a position in global space.
    pub fn to_global_position(&self, position: MapPosition) -> Vec2 {
        const NORMAL: f32 = 3.0 * SectorSize::NORMAL.percentage() as f32;
        let [x, y, _] = position.in_all_directions();
        let hexagon = Vec2::new((2 * x + y) as f32, (y - x) as f32) / NORMAL;
        self.hex_layout.fract_hex_to_world_pos(hexagon)
    }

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

    #[test]
    fn hexagons_have_the_same_position_everywhere() {
        let layout = MapLayout::default();
        for hexagon in Hex::new(7, -30).range(5) {
            let position = layout.to_global_position(hexagon.into());
            assert_eq!(layout.hex_layout.hex_to_world_pos(hexagon), position);
        }
    }

    /// A small sector next to a large one. That's why they can't all be in the center of a hexagon.
    #[test]
    fn sectors_with_different_sizes_touch_each_other() {
        let layout = MapLayout::default();
        let [small, large] = [SectorSize::SMALLEST, SectorSize::LARGEST];
        let distance = (small.percentage() + large.percentage()) as i32;
        let first = MapPosition::new(20, -500);
        for (x, y) in [(distance, -100), (-100, distance), (-distance, 50)] {
            let second = first + MapPosition::new(x, y);
            assert_eq!(distance, first.distance_to(second));

            let [first, second] = [first, second].map(|x| layout.to_global_position(x));
            let sectors_at = |position: Vec2| {
                let is_in_first = layout.is_within_sector(small, position - first);
                let is_in_second = layout.is_within_sector(large, position - second);
                u32::from(is_in_first) + u32::from(is_in_second)
            };
            let way = (0..=1000).map(|x| first.lerp(second, x as f32 / 1000.0));
            // Rounding errors might lead to a different result exactly on the border
            assert!(way.filter(|x| sectors_at(*x) != 1).count() <= 1);
        }
    }
}
