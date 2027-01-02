use crate::constants;
use crate::simulation_time::SimulationTime;
use crate::types::celestial_mass::CelestialMass;
use crate::types::polar_coordinates::PolarCoordinates;
use bevy::prelude::{Component, Vec2};

/// A component used to simulate a celestial body which permanently orbits the center of its sector in a fixed, circular shape.
///
/// Where something is right now only depends on the current [SimulationTime]. None of this ever changes, unless the whole sector
/// gets [locked](game_data::UpgradeEffect::StopOrbits).
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct ConstantOrbit {
    /// The distance to the center.
    radius: f32,
    /// Where this was (or would have been) when the simulation started, in degrees.
    start_angle: f64,
    /// Degrees per second.
    velocity: f32,
    /// Stays at the start angle instead of moving.
    is_locked: bool,
}

impl ConstantOrbit {
    #[inline]
    pub fn new(radius: f32, start_angle: f64, center_mass: &CelestialMass) -> Self {
        Self {
            radius,
            start_angle,
            velocity: Self::calculate_orbit_velocity(radius, center_mass),
            is_locked: false,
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

    #[inline]
    pub fn is_locked(&self) -> bool {
        self.is_locked
    }

    /// Only meant to be used when loading a saved universe.
    #[must_use]
    pub fn with_lock(self, is_locked: bool) -> Self {
        Self { is_locked, ..self }
    }

    /// Stops right where it is, or starts to move again from there.
    pub fn set_locked(&mut self, is_locked: bool, now: &SimulationTime) {
        if is_locked == self.is_locked {
            return;
        }
        let angle = self.angle_at(now);
        self.is_locked = is_locked;
        self.start_angle = match is_locked {
            true => angle,
            false => (angle - self.distance_at(now)).rem_euclid(360.0),
        };
    }

    /// How far it would have moved by now, in degrees.
    fn distance_at(&self, time: &SimulationTime) -> f64 {
        f64::from(self.velocity) * time.total().as_secs_f64()
    }

    /// Returns the angle in degrees, going counterclockwise from 0 up to 360.
    ///
    /// This always starts from scratch, instead of adding a bit during every tick. Things only move by a tiny fraction
    /// of a degree per tick, and most of that would get lost when adding it to a much bigger number.
    #[inline]
    pub fn angle_at(&self, time: &SimulationTime) -> f64 {
        if self.is_locked {
            return self.start_angle;
        }
        (self.start_angle + self.distance_at(time)).rem_euclid(360.0)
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

    #[test]
    fn locked_orbits_continue_from_the_same_place() {
        let mut orbit = ConstantOrbit::new(200.0, 30.0, &sun());
        let angle = orbit.angle_at(&after(1_000));
        orbit.set_locked(true, &after(1_000));
        assert_eq!(angle, orbit.angle_at(&after(1_000)));
        assert_eq!(angle, orbit.angle_at(&after(5_000)));

        orbit.set_locked(false, &after(5_000));
        let distance = |a: f64, b: f64| (a - b + 180.0).rem_euclid(360.0) - 180.0;
        assert!(distance(angle, orbit.angle_at(&after(5_000))).abs() < 0.000_001);
        let moved = distance(orbit.angle_at(&after(5_010)), angle);
        let expected = f64::from(orbit.velocity) * 10.0;
        assert!((moved - expected).abs() < 0.000_001, "{moved}");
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
