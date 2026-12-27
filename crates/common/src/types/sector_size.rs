use crate::constants;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// How large a sector is, compared to [SECTOR_SIZE](constants::SECTOR_SIZE).
///
/// That's its radius in percent, so there's four times as much space with twice the size. It's a whole number, because
/// every machine has to end up with the same map.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct SectorSize(u32);

impl Default for SectorSize {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl SectorSize {
    pub const SMALLEST: Self = Self(75);
    /// Fits exactly into a single hexagon of the [map](super::map_layout::MapLayout).
    pub const NORMAL: Self = Self(100);
    pub const LARGEST: Self = Self(200);

    /// All sizes which are supported, in percent.
    pub const PERCENTAGES: RangeInclusive<u32> = Self::SMALLEST.0..=Self::LARGEST.0;

    /// Uses the closest one if there's no such size.
    pub fn from_percentage(percentage: u32) -> Self {
        Self(percentage.clamp(Self::SMALLEST.0, Self::LARGEST.0))
    }

    pub const fn percentage(self) -> u32 {
        self.0
    }

    /// Turns distances within a normal sector into those within this one.
    pub fn scale(self) -> f32 {
        self.0 as f32 / 100.0
    }

    /// How much there is of something that's spread out as evenly as in a normal sector.
    pub fn of_area(self, amount: u32) -> u32 {
        let result = u64::from(amount) * u64::from(self.0).pow(2) / 10_000;
        result.try_into().unwrap_or(u32::MAX)
    }

    /// The distance from the center to the closest point on the border.
    pub fn incircle_radius(self) -> f32 {
        constants::SECTOR_INCIRCLE_RADIUS * self.scale()
    }

    /// All asteroids come at least this close to the center.
    pub fn asteroid_area_radius(self) -> f32 {
        constants::ASTEROID_AREA_RADIUS * self.scale()
    }

    /// Stations need to be this close to the center if they orbit around it, so that they never get too close to the border.
    pub fn max_orbit_radius(self) -> f32 {
        self.incircle_radius() - constants::MINIMUM_DISTANCE_BETWEEN_STATIONS
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::smallest(75, 0.75, 56)]
    #[case::normal(100, 1.0, 100)]
    #[case::largest(200, 2.0, 400)]
    fn area_grows_faster_than_the_radius(
        #[case] percentage: u32,
        #[case] scale: f32,
        #[case] of_area: u32,
    ) {
        let size = SectorSize::from_percentage(percentage);
        assert_eq!(scale, size.scale());
        assert_eq!(of_area, size.of_area(100));
    }

    #[test]
    fn sizes_are_limited() {
        assert_eq!(SectorSize::SMALLEST, SectorSize::from_percentage(0));
        assert_eq!(SectorSize::LARGEST, SectorSize::from_percentage(u32::MAX));
        assert_eq!(u32::MAX, SectorSize::LARGEST.of_area(u32::MAX));
    }
}
