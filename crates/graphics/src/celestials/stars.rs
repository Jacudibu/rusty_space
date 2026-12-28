//! Decides what a star looks like. The only thing that makes them different from each other is their class: some are blue
//! and really hot, others are red and full of spots. Everything else only depends on their id.

use crate::celestials::PIXEL_SIZE;
use crate::celestials::colors::{self, Palette};
use crate::celestials::materials::StarUniform;
use bevy::color::Color;
use bevy::math::Vec3;
use common::components::SelectableEntity;
use common::types::spectral_class::SpectralClass;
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
    pub class: SpectralClass,
}

impl StarProperties {
    pub fn appearance(&self) -> StarUniform {
        let rng = &mut ChaCha8Rng::seed_from_u64(self.seed.into());

        StarUniform {
            colors: colors::with_random_hue(&choose_palette(self.class), 5.0, rng),
            noise_offset: Vec3::from_array(rng.random::<[f32; 3]>()) * 1000.0,
            extent: EXTENT,
            pixel_size: PIXEL_SIZE / SelectableEntity::Star.radius(),
            tilt: rng.random_range(-0.4..0.4),
            turns_per_hour: rng.random_range(6_u8..12).into(),
            granules: rng.random_range(granules(self.class)),
            spots: rng.random_range(spots(self.class)),
            flames: rng.random_range(flames(self.class)),
        }
    }
}

/// What most of its surface looks like, for whoever only needs a single color. The actual ones are slightly different for
/// every star.
pub fn color_of_star(class: SpectralClass) -> Color {
    let [_, _, color, _, _] = choose_palette(class);
    colors::srgb(color).into()
}

/// From the coldest to the hottest parts of the surface.
fn choose_palette(class: SpectralClass) -> Palette {
    match class {
        SpectralClass::O => [0x3a3fb0, 0x5a66dd, 0x8593f7, 0xb4c0ff, 0xe8edff],
        SpectralClass::B => [0x4568b8, 0x6c93dc, 0x9cbcf2, 0xc9dcfb, 0xf2f8ff],
        SpectralClass::A => [0x7f93c4, 0xa9bbe0, 0xd0dcf2, 0xebf1fb, 0xffffff],
        SpectralClass::F => [0xc48a3a, 0xe8b85c, 0xfbdc8c, 0xfff0bf, 0xfffcec],
        SpectralClass::G => [0xb5560f, 0xe58a1a, 0xfdbb2d, 0xffdc5c, 0xfff5b8],
        SpectralClass::K => [0x8a3015, 0xc9541c, 0xf08a2c, 0xfdb54a, 0xffdc85],
        SpectralClass::M => [0x6b1a1e, 0xa32c22, 0xd94e2a, 0xf27b3d, 0xffb066],
    }
}

/// Only the outer layers of light stars are boiling, and that's where the magnetic fields behind these spots come from.
fn spots(class: SpectralClass) -> RangeInclusive<f32> {
    match class {
        SpectralClass::O | SpectralClass::B | SpectralClass::A => 0.0..=0.0,
        SpectralClass::F => 0.1..=0.3,
        SpectralClass::G => 0.3..=0.6,
        SpectralClass::K => 0.5..=0.8,
        SpectralClass::M => 0.7..=1.0,
    }
}

/// Red dwarfs are known for their flares, and the hottest ones are blowing away their own surface.
fn flames(class: SpectralClass) -> RangeInclusive<f32> {
    match class {
        SpectralClass::O => 0.45..=0.6,
        SpectralClass::B => 0.35..=0.45,
        SpectralClass::A | SpectralClass::F => 0.2..=0.3,
        SpectralClass::G | SpectralClass::K => 0.25..=0.35,
        SpectralClass::M => 0.35..=0.5,
    }
}

/// The heavier a star is, the smaller they are compared to its size.
fn granules(class: SpectralClass) -> RangeInclusive<f32> {
    match class {
        SpectralClass::O | SpectralClass::B | SpectralClass::A => 6.5..=7.5,
        SpectralClass::F | SpectralClass::G => 5.0..=6.0,
        SpectralClass::K => 4.0..=5.0,
        SpectralClass::M => 3.0..=4.0,
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::color::ColorToComponents;
    use bevy::math::Vec4;
    use rstest::rstest;

    fn star(seed: u32, class: SpectralClass) -> StarUniform {
        StarProperties { seed, class }.appearance()
    }

    #[test]
    fn stars_look_different_but_never_change() {
        assert_eq!(star(1, SpectralClass::G), star(1, SpectralClass::G));
        assert_ne!(star(1, SpectralClass::G), star(2, SpectralClass::G));
        assert_ne!(star(1, SpectralClass::G), star(1, SpectralClass::K));
    }

    /// Players should recognize the star they've seen on the preview of the map.
    #[test]
    fn single_colors_are_close_to_the_actual_ones() {
        let classes = [SpectralClass::O, SpectralClass::A, SpectralClass::M];
        for class in classes {
            let expected = color_of_star(class).to_linear().to_vec4();
            for seed in 0..50 {
                let distance_to = |x: SpectralClass| {
                    let colors = star(seed, x).colors;
                    let average = colors[1..].iter().sum::<Vec4>() / 4.0;
                    average.distance(expected)
                };
                assert!(
                    classes
                        .iter()
                        .all(|x| distance_to(*x) >= distance_to(class))
                );
            }
        }
    }

    #[rstest]
    fn all_stars_fit_into_the_limits_of_the_shader(
        #[values(
            SpectralClass::O,
            SpectralClass::B,
            SpectralClass::A,
            SpectralClass::F,
            SpectralClass::G,
            SpectralClass::K,
            SpectralClass::M
        )]
        class: SpectralClass,
    ) {
        for seed in 0..200 {
            let appearance = star(seed, class);
            // They'd jump once per hour otherwise
            assert_eq!(0.0, appearance.turns_per_hour.fract());
            assert!(appearance.turns_per_hour > 0.0);
            // The mesh ends there
            assert!(1.0 + appearance.flames < appearance.extent);
            assert!((0.0..=1.0).contains(&appearance.spots));
        }
    }
}
