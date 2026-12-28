use crate::types::sector_size::SectorSize;
use hexx::Hex;
use serde::{Deserialize, Serialize};
use std::ops::{Add, Sub};

/// Where the center of a sector is on the map. Use a [MapLayout](super::map_layout::MapLayout) to turn it into global space.
///
/// Sectors with different sizes don't fit into a normal grid without any gaps in between, so this is one with much smaller
/// steps. They are whole numbers, because every machine has to end up with the same map.
///
/// It's a hexagonal grid as well, but its axes point towards the edges of the sectors. That makes it easy to know how far
/// two of them are away from each other, see [Self::distance_to].
#[derive(Serialize, Deserialize, Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
#[serde(transparent)]
pub struct MapPosition(Hex);

/// As if all sectors had a [normal size](SectorSize::NORMAL), and were next to each other in a normal grid.
impl From<Hex> for MapPosition {
    fn from(hexagon: Hex) -> Self {
        Self::center_of(hexagon, SectorSize::NORMAL.percentage() as i32)
    }
}

impl Add for MapPosition {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Sub for MapPosition {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl MapPosition {
    /// The three coordinates always add up to zero, so there's no need to know the last one.
    pub const fn new(x: i32, y: i32) -> Self {
        Self(Hex::new(x, y))
    }

    /// How far it's away from the center of the map in each of the three directions in which sectors have an edge.
    pub const fn in_all_directions(self) -> [i32; 3] {
        [self.0.x, self.0.y, self.0.z()]
    }

    /// Two sectors touch each other if this is the same as both of their sizes combined, in percent. They overlap if it's
    /// less than that.
    ///
    /// All sectors are hexagons that face into the same direction. So there are only three directions in which their edges
    /// could touch each other, and only the one matters where they are the furthest away.
    pub fn distance_to(self, other: Self) -> i32 {
        self.0.distance_to(other.0)
    }

    /// How far they'd be away from each other on a screen. Only makes sense when it's compared to other ones.
    pub fn squared_distance_to(self, other: Self) -> i64 {
        let [x, y, _] = (other - self).in_all_directions().map(i64::from);
        x * x + x * y + y * y
    }

    /// Where the center of a hexagon is in a grid with this radius. It's measured from the center to one of the edges, and
    /// uses the same steps as everything else in here.
    pub const fn center_of(hexagon: Hex, radius: i32) -> Self {
        let Hex { x, y } = hexagon;
        Self::new(radius * (x - y), radius * (x + 2 * y))
    }

    /// The opposite of [Self::center_of]: Which hexagon this position belongs to in a grid with this radius. It could be
    /// any of them if it's right in between.
    pub fn hexagon(self, radius: i32) -> Hex {
        let [x, y, _] = self.in_all_directions();
        // Would be a fraction otherwise
        let divisor = 3 * radius;
        let exact = [2 * x + y, y - x, -x - 2 * y];
        let mut rounded = exact.map(|x| (2 * x + divisor).div_euclid(2 * divisor));
        // They have to add up to zero, so whichever got rounded the most depends on the other ones
        let errors = [0, 1, 2].map(|i| (rounded[i] * divisor - exact[i]).abs());
        if errors[0] > errors[1] && errors[0] > errors[2] {
            rounded[0] = -rounded[1] - rounded[2];
        } else if errors[1] > errors[2] {
            rounded[1] = -rounded[0] - rounded[2];
        }
        Hex::new(rounded[0], rounded[1])
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[test]
    fn neighbors_with_a_normal_size_touch_each_other() {
        for sector in Hex::ZERO.range(2) {
            for neighbor in sector.all_neighbors() {
                let distance = MapPosition::from(sector).distance_to(neighbor.into());
                assert_eq!(200, distance);
            }
        }
    }

    #[rstest]
    fn every_position_belongs_to_the_closest_hexagon(#[values(1, 4, 7, 75)] radius: i32) {
        for hexagon in Hex::new(-2, 5).range(3) {
            let center = MapPosition::center_of(hexagon, radius);
            assert_eq!(hexagon, center.hexagon(radius));
            for offset in Hex::ZERO.range(radius as u32) {
                let position = center + MapPosition(offset);
                let actual = MapPosition::center_of(position.hexagon(radius), radius);
                assert!(position.distance_to(actual) <= radius);
            }
        }
    }

    /// Two of them never belong to the same one as soon as they are further away from each other than its opposite edges.
    #[rstest]
    fn hexagons_have_a_limited_size(#[values(1, 4, 7)] radius: i32) {
        for position in Hex::ZERO.range(3 * radius as u32).map(MapPosition) {
            for offset in Hex::ZERO.ring(2 * radius as u32 + 1) {
                let other = position + MapPosition(offset);
                assert_ne!(position.hexagon(radius), other.hexagon(radius));
            }
        }
    }
}
