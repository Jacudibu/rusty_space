use bevy::math::{Dir2, Rot2};
use bevy::prelude::Component;
use std::f32::consts::{PI, TAU};

/// The direction in which something is facing. Things without this component never turn around.
///
/// It consists of the same angle that ends up in save files, so nothing gets rounded by saving and loading.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct Rotation {
    /// Always somewhere in between -PI and PI.
    radians: f32,
}

impl Rotation {
    #[inline]
    #[must_use]
    pub fn from_radians(radians: f32) -> Self {
        let radians = if radians.abs() <= PI {
            radians
        } else {
            (radians + PI).rem_euclid(TAU) - PI
        };
        Self { radians }
    }

    /// Returns something in between -PI and PI.
    #[inline]
    #[must_use]
    pub fn as_radians(&self) -> f32 {
        self.radians
    }

    /// Rotates counterclockwise by the given value in radians.
    #[inline]
    pub fn rotate(&mut self, radians: f32) {
        *self = Self::from_radians(self.radians + radians);
    }

    /// Returns the current forward direction.
    #[inline]
    #[must_use]
    pub fn forward(&self) -> Dir2 {
        Rot2::from(*self) * Dir2::Y
    }
}

impl From<Rotation> for Rot2 {
    #[inline]
    fn from(value: Rotation) -> Self {
        Self::radians(value.radians)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::math::Vec2;
    use rstest::rstest;
    use std::f32::consts::FRAC_PI_2;

    #[rstest]
    #[case::unchanged(1.234, 1.234)]
    #[case::left(PI, PI)]
    #[case::right(-PI, -PI)]
    #[case::too_far_left(PI + 1.0, 1.0 - PI)]
    #[case::too_far_right(-PI - 1.0, PI - 1.0)]
    #[case::multiple_turns(FRAC_PI_2 + 10.0 * TAU, FRAC_PI_2)]
    fn angles_always_stay_in_the_same_range(#[case] radians: f32, #[case] expected: f32) {
        let rotation = Rotation::from_radians(radians);
        assert!((expected - rotation.as_radians()).abs() < 0.00001);

        // Loading a save file must not change anything
        assert_eq!(rotation, Rotation::from_radians(rotation.as_radians()));
    }

    #[test]
    fn rotating_changes_the_forward_direction() {
        let mut rotation = Rotation::from_radians(0.0);
        for expected in [Vec2::NEG_X, Vec2::NEG_Y, Vec2::X, Vec2::Y] {
            rotation.rotate(FRAC_PI_2);
            assert!(rotation.forward().distance(expected) < 0.00001);
        }
    }
}
