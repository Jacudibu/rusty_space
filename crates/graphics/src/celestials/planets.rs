//! Decides what a planet looks like. All of it follows from what the simulation knows about its surface, and everything
//! that's left to chance only depends on its id. So planets always look the same, without having to save any of this.

use crate::celestials::PIXEL_SIZE;
use crate::celestials::colors::{self, Palette, opaque, transparent};
use crate::celestials::materials::PlanetUniform;
use bevy::math::{Vec2, Vec3, Vec4};
use common::components::{Climate, PlanetSurface, SelectableEntity};
use rand::rngs::ChaCha8Rng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

/// Everything that has an influence on what a planet looks like.
#[derive(Copy, Clone, Debug)]
pub struct PlanetProperties {
    /// Leads to different shapes and colors for planets which are the same apart from that.
    pub seed: u32,
    pub surface: PlanetSurface,
    /// In global space. None, if there is no star in the sector.
    pub star_position: Option<Vec2>,
}

/// How far the outermost ring may be away from the center of a planet, in planet radii.
const MAX_RING_RADIUS: f32 = 2.1;
/// The distance from the center to the edges of the mesh, in planet radii.
pub const EXTENT: f32 = MAX_RING_RADIUS + 0.1;

// From the lowest to the highest point of a solid planet. The first two colors are oceans
const OCEANS_AND_FORESTS: Palette = [0x1f4b87, 0x3681b4, 0x86b35a, 0x4a8a4c, 0x8c8264];
const OCEANS_AND_STEPPES: Palette = [0x23457a, 0x3f7fa3, 0xc2b070, 0x8b9a4e, 0x7a6650];
const OCEANS_AND_STRANGE_PLANTS: Palette = [0x1d5563, 0x35909a, 0xb58ab0, 0x7f5590, 0x5c4a6b];
// The first two colors are lava
const MOLTEN_ROCK: Palette = [0xffd45c, 0xf57c28, 0x40282f, 0x54353a, 0x6d484a];
const MOLTEN_BASALT: Palette = [0xffb347, 0xe0492b, 0x2c2a35, 0x3e3a48, 0x565163];
const SAND: Palette = [0xa65f3e, 0xbf7a4b, 0xd9a066, 0xe8bf85, 0xf3dcae];
const RED_SAND: Palette = [0x7d3b32, 0x9a4b38, 0xb9633f, 0xd08452, 0xe3ab77];
const ICE: Palette = [0x4a78ac, 0x7ab0d4, 0xb9d9ea, 0xdcedf5, 0xf6fbfd];
const DIRTY_ICE: Palette = [0x59708f, 0x8da6b8, 0xc4ccd0, 0xdfe3e2, 0xf4f4f0];
const BURNT_ROCK: Palette = [0x5b4a45, 0x6f5a50, 0x87705f, 0x9c8570, 0xb59f87];
const ROCK: Palette = [0x66636b, 0x7b777d, 0x918c90, 0xa7a2a3, 0xbfbab8];
const ICY_ROCK: Palette = [0x5d6a7c, 0x748496, 0x90a0ae, 0xafbcc6, 0xd0d9df];

// All the bands of a gas giant
const GLOWING_GAS: Palette = [0x3a1d3d, 0x6d2a48, 0xab4346, 0xdf7c45, 0xf8c06c];
const WATER_CLOUDS: Palette = [0x5f86ae, 0x8bb0cc, 0xbdd4de, 0xe3ebe9, 0xf7f4e8];
const AMMONIA_CLOUDS: Palette = [0x8b5943, 0xb57f58, 0xd4a577, 0xe9cea5, 0xf6e9d0];
const GOLDEN_CLOUDS: Palette = [0x94704a, 0xbd9860, 0xd9ba80, 0xead5a4, 0xf6ebcb];
const METHANE: Palette = [0x243f78, 0x3263a5, 0x4a8bc6, 0x7ab6dc, 0xb3dbe9];
const PALE_METHANE: Palette = [0x3d8796, 0x5aa9b2, 0x84c6c8, 0xaedcd9, 0xd6efe9];

impl PlanetProperties {
    pub fn appearance(&self) -> PlanetUniform {
        let rng = &mut ChaCha8Rng::seed_from_u64(self.seed.into());

        let kind = match self.surface {
            PlanetSurface::WithAtmosphere(climate) => planet_with_atmosphere(climate, rng),
            PlanetSurface::WithoutAtmosphere(climate) => planet_without_atmosphere(climate, rng),
            PlanetSurface::Gas(climate) => gas_giant(climate, rng),
        };

        PlanetUniform {
            noise_offset: Vec3::from_array(rng.random::<[f32; 3]>()) * 1000.0,
            is_gas_giant: matches!(self.surface, PlanetSurface::Gas(_)).into(),
            star_position: self.star_position.unwrap_or_default(),
            has_star: self.star_position.is_some().into(),
            extent: EXTENT,
            pixel_size: PIXEL_SIZE / SelectableEntity::Celestial.radius(),
            tilt: rng.random_range(-0.6..0.6),
            ..kind
        }
    }
}

fn planet_with_atmosphere(climate: Climate, rng: &mut ChaCha8Rng) -> PlanetUniform {
    let base = PlanetUniform {
        turns_per_hour: rng.random_range(18_u8..32).into(),
        ice_latitude: 2.0,
        ..Default::default()
    };
    match climate {
        Climate::Molten => PlanetUniform {
            surface: choose_colors(&[MOLTEN_ROCK, MOLTEN_BASALT], rng),
            atmosphere: transparent(0xff8a4a, 0.35),
            has_lava: 1,
            sea_level: rng.random_range(0.14..0.24),
            ..base
        },
        Climate::Hot => PlanetUniform {
            surface: choose_colors(&[SAND, RED_SAND], rng),
            clouds: opaque(0xf7e6c8),
            atmosphere: transparent(0xf2c48d, 0.4),
            sea_level: rng.random_range(0.36..0.44),
            cloud_cover: rng.random_range(0.0..0.3),
            ..base
        },
        Climate::Temperate => PlanetUniform {
            surface: choose_colors(
                &[
                    OCEANS_AND_FORESTS,
                    OCEANS_AND_FORESTS,
                    OCEANS_AND_STEPPES,
                    OCEANS_AND_STRANGE_PLANTS,
                ],
                rng,
            ),
            detail: opaque(0xeef6fa),
            clouds: opaque(0xf4f8fb),
            atmosphere: transparent(0x8fc7f0, 0.5),
            sea_level: rng.random_range(0.46..0.56),
            ice_latitude: rng.random_range(0.82..0.95),
            cloud_cover: rng.random_range(0.2..0.42),
            ..base
        },
        Climate::Cold => PlanetUniform {
            surface: choose_colors(&[ICE, DIRTY_ICE], rng),
            detail: opaque(0xf8fcfe),
            clouds: opaque(0xffffff),
            atmosphere: transparent(0xb4dcf5, 0.35),
            sea_level: rng.random_range(0.38..0.48),
            ice_latitude: rng.random_range(0.6..0.8),
            cloud_cover: rng.random_range(0.1..0.3),
            ..base
        },
    }
}

fn planet_without_atmosphere(climate: Climate, rng: &mut ChaCha8Rng) -> PlanetUniform {
    let palette = match climate {
        Climate::Molten | Climate::Hot => BURNT_ROCK,
        Climate::Temperate => ROCK,
        Climate::Cold => ICY_ROCK,
    };
    PlanetUniform {
        surface: choose_colors(&[palette], rng),
        turns_per_hour: rng.random_range(8_u8..20).into(),
        ice_latitude: 2.0,
        sea_level: 0.45,
        craters: rng.random_range(0.35..0.6),
        ..Default::default()
    }
}

fn gas_giant(climate: Climate, rng: &mut ChaCha8Rng) -> PlanetUniform {
    let (palettes, storm, atmosphere): (&[Palette], _, _) = match climate {
        Climate::Molten | Climate::Hot => (&[GLOWING_GAS], 0xffe3a1, 0xf59a5c),
        Climate::Temperate => (&[WATER_CLOUDS], 0x4f77a3, 0xcfe4ef),
        // Those which are really far away are blue
        Climate::Cold => *[
            (&[AMMONIA_CLOUDS, GOLDEN_CLOUDS][..], 0xb04a35, 0xf3dcb6),
            (&[METHANE, PALE_METHANE][..], 0x1f3a6e, 0x9fd6ee),
        ]
        .choose(rng)
        .expect("There are two options"),
    };
    let has_rings = rng.random_bool(0.4);
    PlanetUniform {
        surface: choose_colors(palettes, rng),
        detail: opaque(storm),
        atmosphere: transparent(atmosphere, 0.4),
        turns_per_hour: rng.random_range(30_u8..50).into(),
        bands: rng.random_range(3.0..6.0),
        turbulence: rng.random_range(0.15..0.45),
        ring: opaque(0xd8c4a4),
        ring_inner: if has_rings {
            rng.random_range(1.25..1.45)
        } else {
            0.0
        },
        ring_outer: if has_rings {
            rng.random_range(1.75..MAX_RING_RADIUS)
        } else {
            0.0
        },
        ..Default::default()
    }
}

/// Every planet gets slightly different colors, even if it's using the same palette as others.
fn choose_colors(palettes: &[Palette], rng: &mut ChaCha8Rng) -> [Vec4; 5] {
    let palette = palettes.choose(rng).expect("There's always at least one");
    colors::with_random_hue(palette, 10.0, rng)
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    fn planet(seed: u32, surface: PlanetSurface) -> PlanetUniform {
        let star_position = Some(Vec2::ZERO);
        PlanetProperties {
            seed,
            surface,
            star_position,
        }
        .appearance()
    }

    #[test]
    fn there_are_only_clouds_if_there_is_an_atmosphere() {
        let earth = planet(1, PlanetSurface::WithAtmosphere(Climate::Temperate));
        assert!(earth.atmosphere.w > 0.0 && earth.cloud_cover > 0.0);
        assert_eq!(0.0, earth.craters);

        let moon = planet(1, PlanetSurface::WithoutAtmosphere(Climate::Temperate));
        assert_eq!((0.0, 0.0), (moon.atmosphere.w, moon.cloud_cover));
        assert!(moon.craters > 0.0);
    }

    #[test]
    fn planets_look_different_but_never_change() {
        for surface in [
            PlanetSurface::WithAtmosphere(Climate::Temperate),
            PlanetSurface::Gas(Climate::Temperate),
        ] {
            assert_eq!(planet(1, surface), planet(1, surface));
            assert_ne!(planet(1, surface), planet(2, surface));
        }
    }

    #[rstest]
    fn all_planets_fit_into_the_limits_of_the_shader(
        #[values(
            PlanetSurface::WithAtmosphere,
            PlanetSurface::WithoutAtmosphere,
            PlanetSurface::Gas
        )]
        surface: fn(Climate) -> PlanetSurface,
        #[values(Climate::Molten, Climate::Hot, Climate::Temperate, Climate::Cold)]
        climate: Climate,
    ) {
        for seed in 0..200 {
            let appearance = planet(seed, surface(climate));
            // They'd jump once per hour otherwise
            assert_eq!(0.0, appearance.turns_per_hour.fract());
            assert!(appearance.turns_per_hour > 0.0);
            // The mesh ends there
            assert!(appearance.ring_outer < appearance.extent);
            // They'd be inside of the planet otherwise
            assert!(appearance.ring_outer == 0.0 || appearance.ring_inner > 1.0);
        }
    }
}
