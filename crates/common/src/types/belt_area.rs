use crate::constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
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
            < MINIMUM_DISTANCE_BETWEEN_STATIONS + self.width / 2.0
    }
}
