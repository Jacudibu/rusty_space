use crate::constants;
use crate::simulation_time::SimulationTime;
use crate::types::celestial_mass::CelestialMass;
use crate::types::polar_coordinates::PolarCoordinates;
use bevy::prelude::{Component, Vec2};

/// A component used to simulate a celestial body which permanently orbits the center of its sector in a fixed, circular shape.
///
/// None of this ever changes. Where something is right now only depends on the current [SimulationTime].
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct ConstantOrbit {
    /// The distance to the center.
    radius: f32,
    /// Where this was (or would have been) when the simulation started, in degrees.
    start_angle: f64,
    /// Degrees per second.
    velocity: f32,
}

impl ConstantOrbit {
    #[inline]
    pub fn new(radius: f32, start_angle: f64, center_mass: &CelestialMass) -> Self {
        Self {
            radius,
            start_angle,
            velocity: Self::calculate_orbit_velocity(radius, center_mass),
        }
    }

    /// Creates an orbit for something that is at the given local position right now.
    pub fn starting_from(
        local_position: Vec2,
        center_mass: &CelestialMass,
        now: &SimulationTime,
    ) -> Self {
        let position = PolarCoordinates::from_cartesian(&local_position);
        let mut orbit = Self::new(position.radial_distance, 0.0, center_mass);
        orbit.start_angle = (f64::from(position.angle) - orbit.angle_at(now)).rem_euclid(360.0);
        orbit
    }

    fn calculate_orbit_velocity(orbit_radius: f32, center_mass: &CelestialMass) -> f32 {
        if orbit_radius == 0.0 {
            // This is the center itself. Dividing by zero would result in an invalid position.
            return 0.0;
        }

        // Instead of using the true gravitational constant, we can just adjust this value for our simulation until it "feels" right.
        ((constants::GRAVITATIONAL_CONSTANT * center_mass.as_stellar_mass()) / orbit_radius).sqrt()
    }

    #[inline]
    pub fn radius(&self) -> f32 {
        self.radius
    }

    #[inline]
    pub fn start_angle(&self) -> f64 {
        self.start_angle
    }

    /// Returns the angle in degrees, going counterclockwise from 0 up to 360.
    ///
    /// This always starts from scratch, instead of adding a bit during every tick. Things only move by a tiny fraction
    /// of a degree per tick, and most of that would get lost when adding it to a much bigger number.
    #[inline]
    pub fn angle_at(&self, time: &SimulationTime) -> f64 {
        let distance = f64::from(self.velocity) * time.total().as_secs_f64();
        (self.start_angle + distance).rem_euclid(360.0)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::celestial_mass::{EarthMass, SolarMass};
    use rstest::rstest;
    use std::time::Duration;

    fn sun() -> CelestialMass {
        CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))
    }

    fn earth() -> CelestialMass {
        CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0))
    }

    fn after(seconds: u64) -> SimulationTime {
        SimulationTime::restore(Duration::from_secs(seconds), 0)
    }

    #[test]
    fn everything_moves_slower_around_a_planet() {
        let around_sun = ConstantOrbit::new(100.0, 90.0, &sun()).velocity;
        let around_earth = ConstantOrbit::new(100.0, 90.0, &earth()).velocity;

        assert!((around_sun - 0.258).abs() < 0.001, "{around_sun}");
        // The sun is 332,946 times heavier, and the velocity depends on the square root of that.
        let ratio = around_sun / around_earth;
        assert!((ratio - 577.0).abs() < 0.1, "{ratio}");
    }

    #[test]
    fn the_center_does_not_move() {
        let orbit = ConstantOrbit::new(0.0, 90.0, &sun());

        assert_eq!(90.0, orbit.angle_at(&after(0)));
        assert_eq!(90.0, orbit.angle_at(&after(1000)));
    }

    /// Everything around a planet is so slow that a single tick barely makes a difference.
    #[rstest]
    fn everything_moves_at_a_constant_velocity(
        #[values(sun(), earth())] center_mass: CelestialMass,
        #[values(0.0, 100.0, 300.0, 359.9)] start_angle: f64,
        #[values(0, 1_000_000_000)] start: u64,
    ) {
        let orbit = ConstantOrbit::new(200.0, start_angle, &center_mass);

        let mut previous = orbit.angle_at(&after(start));
        for second in 1..1000 {
            let angle = orbit.angle_at(&after(start + second));
            assert!((0.0..360.0).contains(&angle));
            let distance = (angle - previous).rem_euclid(360.0);
            let ratio = distance / f64::from(orbit.velocity);
            assert!((ratio - 1.0).abs() < 0.001, "{ratio}");
            previous = angle;
        }
    }

    #[rstest]
    fn orbits_start_at_the_current_position(
        #[values(0, 1234, 1_000_000)] seconds: u64,
        #[values(
            Vec2::new(100.0, 0.0),
            Vec2::new(0.0, 100.0),
            Vec2::new(-30.0, -40.0),
            Vec2::new(10.0, -0.001)
        )]
        position: Vec2,
    ) {
        let now = after(seconds);
        let orbit = ConstantOrbit::starting_from(position, &sun(), &now);

        let polar = PolarCoordinates::new(orbit.radius(), orbit.angle_at(&now) as f32);
        let distance = polar.to_cartesian().distance(position);
        assert!(distance < 0.001, "{distance}");
    }
}
