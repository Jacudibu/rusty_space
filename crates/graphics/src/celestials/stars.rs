//! Decides what a star looks like. The only thing that makes them different from each other is their mass: heavy ones are
//! blue and really hot, light ones are red and full of spots. Everything else only depends on their id.

use crate::celestials::PIXEL_SIZE;
use crate::celestials::colors::{self, Palette};
use crate::celestials::materials::StarUniform;
use bevy::math::Vec3;
use common::components::SelectableEntity;
use common::types::celestial_mass::CelestialMass;
use rand::rngs::ChaCha8Rng;
use rand::{RngExt, SeedableRng};
use std::ops::RangeInclusive;

/// The distance from the center to the edges of the mesh, in star radii. The glow ends there.
pub const EXTENT: f32 = 1.7;

/// Everything that has an influence on what a star looks like.
#[derive(Copy, Clone, Debug)]
pub struct StarProperties {
    /// Leads to different shapes and colors for stars which are the same apart from that.
    pub seed: u32,
    pub mass: CelestialMass,
}

/// How astronomers sort stars by their temperature, which depends on the mass for as long as they are burning hydrogen.
/// See <https://en.wikipedia.org/wiki/Stellar_classification#Harvard_spectral_classification>
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum SpectralClass {
    /// Blue
    O,
    /// Light blue
    B,
    /// White, with a hint of blue
    A,
    /// Pale yellow
    F,
    /// Yellow, like our sun
    G,
    /// Orange
    K,
    /// Red, those are the most common ones
    M,
}

impl SpectralClass {
    fn new(mass: CelestialMass) -> Self {
        // In percent of the mass of our sun
        match mass.as_stellar_mass() {
            1600.0.. => Self::O,
            210.0.. => Self::B,
            140.0.. => Self::A,
            104.0.. => Self::F,
            80.0.. => Self::G,
            45.0.. => Self::K,
            _ => Self::M,
        }
    }

    /// From the coldest to the hottest parts of the surface.
    fn palette(self) -> Palette {
        match self {
            Self::O => [0x3a3fb0, 0x5a66dd, 0x8593f7, 0xb4c0ff, 0xe8edff],
            Self::B => [0x4568b8, 0x6c93dc, 0x9cbcf2, 0xc9dcfb, 0xf2f8ff],
            Self::A => [0x7f93c4, 0xa9bbe0, 0xd0dcf2, 0xebf1fb, 0xffffff],
            Self::F => [0xc48a3a, 0xe8b85c, 0xfbdc8c, 0xfff0bf, 0xfffcec],
            Self::G => [0xb5560f, 0xe58a1a, 0xfdbb2d, 0xffdc5c, 0xfff5b8],
            Self::K => [0x8a3015, 0xc9541c, 0xf08a2c, 0xfdb54a, 0xffdc85],
            Self::M => [0x6b1a1e, 0xa32c22, 0xd94e2a, 0xf27b3d, 0xffb066],
        }
    }

    /// Only the outer layers of light stars are boiling, and that's where the magnetic fields behind these spots come from.
    fn spots(self) -> RangeInclusive<f32> {
        match self {
            Self::O | Self::B | Self::A => 0.0..=0.0,
            Self::F => 0.1..=0.3,
            Self::G => 0.3..=0.6,
            Self::K => 0.5..=0.8,
            Self::M => 0.7..=1.0,
        }
    }

    /// Red dwarfs are known for their flares, and the hottest ones are blowing away their own surface.
    fn flames(self) -> RangeInclusive<f32> {
        match self {
            Self::O => 0.45..=0.6,
            Self::B => 0.35..=0.45,
            Self::A | Self::F => 0.2..=0.3,
            Self::G | Self::K => 0.25..=0.35,
            Self::M => 0.35..=0.5,
        }
    }

    /// The heavier a star is, the smaller they are compared to its size.
    fn granules(self) -> RangeInclusive<f32> {
        match self {
            Self::O | Self::B | Self::A => 6.5..=7.5,
            Self::F | Self::G => 5.0..=6.0,
            Self::K => 4.0..=5.0,
            Self::M => 3.0..=4.0,
        }
    }
}

impl StarProperties {
    pub fn appearance(&self) -> StarUniform {
        let class = SpectralClass::new(self.mass);
        let rng = &mut ChaCha8Rng::seed_from_u64(self.seed.into());

        StarUniform {
            colors: colors::with_random_hue(&class.palette(), 5.0, rng),
            noise_offset: Vec3::from_array(rng.random::<[f32; 3]>()) * 1000.0,
            extent: EXTENT,
            pixel_size: PIXEL_SIZE / SelectableEntity::Star.radius(),
            tilt: rng.random_range(-0.4..0.4),
            turns_per_hour: rng.random_range(6_u8..12).into(),
            granules: rng.random_range(class.granules()),
            spots: rng.random_range(class.spots()),
            flames: rng.random_range(class.flames()),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use common::types::celestial_mass::SolarMass;
    use rstest::rstest;

    fn star(seed: u32, percent_of_solar_mass: u32) -> StarProperties {
        let (whole, fraction) = (percent_of_solar_mass / 100, percent_of_solar_mass % 100);
        StarProperties {
            seed,
            mass: CelestialMass::SolarMass(SolarMass::from_solar_mass(whole, fraction as u8)),
        }
    }

    #[rstest]
    #[case::proxima_centauri(12, SpectralClass::M)]
    #[case::cygni_61(70, SpectralClass::K)]
    #[case::sun(100, SpectralClass::G)]
    #[case::upsilon_andromedae(130, SpectralClass::F)]
    #[case::sirius(206, SpectralClass::A)]
    #[case::regulus(380, SpectralClass::B)]
    #[case::theta_orionis(3300, SpectralClass::O)]
    fn heavy_stars_are_hotter(#[case] percent_of_solar_mass: u32, #[case] expected: SpectralClass) {
        let star = star(1, percent_of_solar_mass);
        assert_eq!(expected, SpectralClass::new(star.mass));
    }

    #[test]
    fn stars_look_different_but_never_change() {
        assert_eq!(star(1, 100).appearance(), star(1, 100).appearance());
        assert_ne!(star(1, 100).appearance(), star(2, 100).appearance());
    }

    #[rstest]
    fn all_stars_fit_into_the_limits_of_the_shader(
        #[values(12, 70, 100, 130, 206, 380, 3300)] percent_of_solar_mass: u32,
    ) {
        for seed in 0..200 {
            let appearance = star(seed, percent_of_solar_mass).appearance();
            // They'd jump once per hour otherwise
            assert_eq!(0.0, appearance.turns_per_hour.fract());
            assert!(appearance.turns_per_hour > 0.0);
            // The mesh ends there
            assert!(1.0 + appearance.flames < appearance.extent);
            assert!((0.0..=1.0).contains(&appearance.spots));
        }
    }
}
