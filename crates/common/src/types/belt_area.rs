use crate::constants::{ASTEROID_BELT_WIDTHS, DISTANCE_BETWEEN_STATIONS_AND_BELTS};
use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

/// The ring that belongs to an [AsteroidBelt](crate::components::AsteroidBelt). None of its asteroids ever leaves it.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct BeltArea {
    /// The distance between the star and the middle of the belt.
    pub orbit_radius: f32,
    /// From the innermost to the outermost asteroid, including the size of the asteroids themselves.
    pub width: f32,
}

impl BeltArea {
    /// The width is a share of the radius. If there's no space for that, it uses the closest one that fits.
    pub fn with_relative_width(orbit_radius: f32, share: f32) -> Self {
        Self {
            orbit_radius,
            width: (orbit_radius * share)
                .clamp(*ASTEROID_BELT_WIDTHS.start(), *ASTEROID_BELT_WIDTHS.end()),
        }
    }

    /// The distances between the star and both edges of the belt.
    pub fn borders(&self) -> [f32; 2] {
        let half_width = self.width / 2.0;
        [
            self.orbit_radius - half_width,
            self.orbit_radius + half_width,
        ]
    }

    /// Whether this is in the way of a station. The asteroids are everywhere sooner or later, so it doesn't matter where
    /// they are right now.
    pub fn is_too_close_to(&self, station: Vec2) -> bool {
        (station.length() - self.orbit_radius).abs()
            < DISTANCE_BETWEEN_STATIONS_AND_BELTS + self.width / 2.0
    }
}
