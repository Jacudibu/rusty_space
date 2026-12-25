use crate::constants;
use crate::types::celestial_mass::CelestialMass;
use crate::types::polar_coordinates::PolarCoordinates;
use bevy::prelude::Component;

/// A component used to simulate a celestial body which permanently orbits some point in space in a fixed, circular shape
#[derive(Component)]
pub struct ConstantOrbit {
    /// The current position of this entity represented as [PolarCoordinates].
    pub polar_coordinates: PolarCoordinates,
    /// The velocity at which we are moving forward.
    pub velocity: f32,
}

impl ConstantOrbit {
    #[inline]
    pub fn new(polar_coordinates: PolarCoordinates, center_mass: &CelestialMass) -> Self {
        Self {
            velocity: Self::calculate_orbit_velocity(
                polar_coordinates.radial_distance,
                center_mass,
            ),
            polar_coordinates,
        }
    }

    fn calculate_orbit_velocity(orbit_radius: f32, center_mass: &CelestialMass) -> f32 {
        if orbit_radius == 0.0 {
            // This is the center itself. Dividing by zero would result in an invalid position.
            return 0.0;
        }

        // Instead of using the true gravitational constant, we can just adjust this value for our simulation until it "feels" right.
        ((constants::GRAVITATIONAL_CONSTANT * center_mass.as_stellar_mass()) / orbit_radius).sqrt()
    }

    /// Moves this celestial body forward in its rotational path.
    #[inline]
    pub fn advance(&mut self, delta: f32) {
        self.polar_coordinates.angle += self.velocity * delta;
        if self.polar_coordinates.angle >= 360.0 {
            self.polar_coordinates.angle -= 360.0;
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::celestial_mass::{EarthMass, SolarMass};

    fn sun() -> CelestialMass {
        CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))
    }

    fn earth() -> CelestialMass {
        CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0))
    }

    fn create_orbit(radius: f32, center_mass: CelestialMass) -> ConstantOrbit {
        ConstantOrbit::new(PolarCoordinates::new(radius, 90.0), &center_mass)
    }

    #[test]
    fn everything_moves_slower_around_a_planet() {
        let around_sun = create_orbit(100.0, sun()).velocity;
        let around_earth = create_orbit(100.0, earth()).velocity;

        assert!((around_sun - 0.258).abs() < 0.001, "{around_sun}");
        // The sun is 332,946 times heavier, and the velocity depends on the square root of that.
        let ratio = around_sun / around_earth;
        assert!((ratio - 577.0).abs() < 0.1, "{ratio}");
    }

    #[test]
    fn the_center_does_not_move() {
        let mut orbit = create_orbit(0.0, sun());
        orbit.advance(1.0);

        assert_eq!(90.0, orbit.polar_coordinates.angle);
    }
}
