use bevy::math::ops;
use bevy::prelude::Vec2;

/// Represents a position in PolarCoordinates.
pub struct PolarCoordinates {
    /// The radial coordinate r, indicating our distance from the pole.
    pub radial_distance: f32,
    /// The polar angle. 0 when pointing to the right, increasing counterclockwise up to 360 after going full circle.
    pub angle: f32,
}

impl PolarCoordinates {
    /// Creates a new instance of [Self]
    pub fn new(radial_distance: f32, angle: f32) -> Self {
        Self {
            radial_distance,
            angle,
        }
    }

    /// Converts a regular position represented as a [Vec2] into [PolarCoordinates].
    pub fn from_cartesian(pos: &Vec2) -> Self {
        let mut angle_in_radians = ops::atan2(pos.y, pos.x);

        // Ensure we are in [0,2pi[ rather than [-pi,pi[
        if angle_in_radians < 0.0 {
            angle_in_radians += std::f32::consts::TAU;
        }

        Self {
            radial_distance: (pos.x * pos.x + pos.y * pos.y).sqrt(),
            angle: angle_in_radians.to_degrees(),
        }
    }

    /// Converts self into a [Vec2]
    pub fn to_cartesian(&self) -> Vec2 {
        Vec2 {
            x: self.radial_distance * ops::cos(self.angle.to_radians()),
            y: self.radial_distance * ops::sin(self.angle.to_radians()),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::Rot2;
    use rstest::rstest;

    // TODO: Extract into some type of test crate or use approx or something
    macro_rules! assert_floating_eq {
        ($x:expr, $y:expr, $d:expr) => {
            if $x - $y > $d || $y - $x > $d {
                panic!(
                    r#"assertion failed: `(left == right (with max difference < {:?})`
   left: `{:?}`,
  right: `{:?}`"#,
                    $d, $x, $y
                );
            }
        };
    }

    #[rstest]
    #[case(11.0, 55.0)]
    #[case(-22.0, 66.0)]
    #[case(33.0, -77.0)]
    #[case(-44.0, -88.0)]
    fn round_trip(#[case] x: f32, #[case] y: f32) {
        let vec = Vec2::new(x, y);
        let polar = PolarCoordinates::from_cartesian(&vec);
        let back = polar.to_cartesian();
        assert_floating_eq!(vec.x, back.x, 0.0001);
        assert_floating_eq!(vec.y, back.y, 0.0001);
    }

    /// Even a tiny difference is enough to end up with two different universes after a while.
    /// If this fails, something is using the functions of the operating system instead of [bevy::math::ops].
    #[rstest]
    #[case::to_cartesian(295379562, |angle| PolarCoordinates::new(1000.0, angle).to_cartesian())]
    #[case::from_cartesian(3327226730, |angle| {
        let polar = PolarCoordinates::from_cartesian(&Vec2::new(angle - 180.0, 123.0));
        Vec2::new(polar.radial_distance, polar.angle)
    })]
    #[case::rotation(485791371, |angle| {
        let rotation = Rot2::degrees(angle);
        Vec2::new(rotation.sin, rotation.cos)
    })]
    #[case::angle(3801500992, |angle| Vec2::splat(Vec2::new(angle - 180.0, 123.0).to_angle()))]
    fn every_system_calculates_the_same_numbers(
        #[case] expected_checksum: u32,
        #[case] calculate: fn(f32) -> Vec2,
    ) {
        let checksum = (0..3600)
            .flat_map(|i| calculate(i as f32 / 10.0).to_array())
            .fold(0u32, |checksum, value| {
                checksum.wrapping_mul(31).wrapping_add(value.to_bits())
            });

        assert_eq!(expected_checksum, checksum);
    }
}
