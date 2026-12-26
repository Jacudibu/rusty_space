//! Decides what a planet looks like. All of it follows from what the simulation knows about the planet, and everything
//! that's left to chance only depends on its id. So planets always look the same, without having to save any of this.

use crate::planets::material::PlanetUniform;
use bevy::color::{Alpha, Color, ColorToComponents, Hue, LinearRgba, Srgba};
use bevy::math::{Vec2, Vec3, Vec4, ops};
use common::components::SelectableEntity;
use common::types::celestial_mass::CelestialMass;
use rand::rngs::ChaCha8Rng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

/// Everything that has an influence on what a planet looks like.
#[derive(Copy, Clone, Debug)]
pub struct PlanetProperties {
    /// Leads to different shapes and colors for planets which are the same apart from that.
    pub seed: u32,
    pub is_gas_giant: bool,
    pub mass: CelestialMass,
    /// None, if there is no star in the sector.
    pub star: Option<StarProperties>,
}

#[derive(Copy, Clone, Debug)]
pub struct StarProperties {
    pub mass: CelestialMass,
    /// In global space.
    pub position: Vec2,
    pub distance_to_planet: f32,
}

/// The distance at which a planet is as warm as earth, if its star is as heavy as the sun.
const EARTH_DISTANCE: f32 = 240.0;
/// How warm earth would be without its atmosphere, in Kelvin.
const EARTH_TEMPERATURE: f32 = 278.0;
/// Lighter planets can't hold on to an atmosphere. Mars is right at the edge, it only has a very thin one.
const MIN_MASS_FOR_ATMOSPHERE: f32 = 0.1;

/// How far the outermost ring may be away from the center of a planet, in planet radii.
const MAX_RING_RADIUS: f32 = 2.1;
/// The distance from the center to the edges of the mesh, in planet radii.
pub const EXTENT: f32 = MAX_RING_RADIUS + 0.1;

/// The pixels of our pixel art always have the same size, so larger planets have more details.
const PIXEL_SIZE: f32 = 0.5;

/// From the lowest to the highest point of a solid planet, or the bands of a gas giant.
type Palette = [u32; 5];

// The first two colors are oceans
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

const GLOWING_GAS: Palette = [0x3a1d3d, 0x6d2a48, 0xab4346, 0xdf7c45, 0xf8c06c];
const WATER_CLOUDS: Palette = [0x5f86ae, 0x8bb0cc, 0xbdd4de, 0xe3ebe9, 0xf7f4e8];
const AMMONIA_CLOUDS: Palette = [0x8b5943, 0xb57f58, 0xd4a577, 0xe9cea5, 0xf6e9d0];
const GOLDEN_CLOUDS: Palette = [0x94704a, 0xbd9860, 0xd9ba80, 0xead5a4, 0xf6ebcb];
const METHANE: Palette = [0x243f78, 0x3263a5, 0x4a8bc6, 0x7ab6dc, 0xb3dbe9];
const PALE_METHANE: Palette = [0x3d8796, 0x5aa9b2, 0x84c6c8, 0xaedcd9, 0xd6efe9];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Climate {
    /// Hot enough to melt rock
    Molten,
    /// Too hot for liquid water
    Hot,
    /// Just right for oceans
    Temperate,
    /// Everything is frozen
    Cold,
}

impl Climate {
    fn new(star: Option<StarProperties>) -> Self {
        // It's rather chilly without a star
        let temperature = star.map_or(0.0, |x| x.temperature_of_planet());
        match temperature {
            450.0.. => Self::Molten,
            320.0.. => Self::Hot,
            250.0.. => Self::Temperate,
            _ => Self::Cold,
        }
    }
}

impl StarProperties {
    /// In Kelvin.
    fn temperature_of_planet(&self) -> f32 {
        let solar_masses = self.mass.as_stellar_mass() * 0.01;
        // Stars get a lot brighter the heavier they are
        let brightness = ops::powf(solar_masses, 3.5);
        let distance = self.distance_to_planet.max(1.0) / EARTH_DISTANCE;
        EARTH_TEMPERATURE * ops::powf(brightness, 0.25) / distance.sqrt()
    }
}

impl PlanetProperties {
    pub fn appearance(&self) -> PlanetUniform {
        let climate = Climate::new(self.star);
        let rng = &mut ChaCha8Rng::seed_from_u64(self.seed.into());

        let kind = if self.is_gas_giant {
            gas_giant(climate, rng)
        } else if self.mass.as_earth_mass() < MIN_MASS_FOR_ATMOSPHERE {
            planet_without_atmosphere(climate, rng)
        } else {
            planet_with_atmosphere(climate, rng)
        };

        let size = if self.is_gas_giant {
            SelectableEntity::GasGiant
        } else {
            SelectableEntity::Planet
        };

        PlanetUniform {
            noise_offset: Vec3::from_array(rng.random::<[f32; 3]>()) * 1000.0,
            is_gas_giant: self.is_gas_giant.into(),
            star_position: self.star.map_or(Vec2::ZERO, |x| x.position),
            has_star: self.star.is_some().into(),
            extent: EXTENT,
            pixel_size: PIXEL_SIZE / size.radius(),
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
    let hue = rng.random_range(-10.0..10.0);
    palette.map(|x| LinearRgba::from(Color::from(srgb(x)).rotate_hue(hue)).to_vec4())
}

fn srgb(hex: u32) -> Srgba {
    let [_, red, green, blue] = hex.to_be_bytes();
    Srgba::rgb_u8(red, green, blue)
}

fn opaque(hex: u32) -> Vec4 {
    transparent(hex, 1.0)
}

fn transparent(hex: u32, alpha: f32) -> Vec4 {
    LinearRgba::from(srgb(hex)).with_alpha(alpha).to_vec4()
}

#[cfg(test)]
mod test {
    use super::*;
    use common::types::celestial_mass::{EarthMass, SolarMass};
    use rstest::rstest;

    fn planet(seed: u32, is_gas_giant: bool, distance: f32) -> PlanetProperties {
        PlanetProperties {
            seed,
            is_gas_giant,
            mass: CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0)),
            star: Some(star(100, distance)),
        }
    }

    fn star(percent_of_solar_mass: u32, distance_to_planet: f32) -> StarProperties {
        let (whole, fraction) = (percent_of_solar_mass / 100, percent_of_solar_mass % 100);
        StarProperties {
            mass: CelestialMass::SolarMass(SolarMass::from_solar_mass(whole, fraction as u8)),
            position: Vec2::ZERO,
            distance_to_planet,
        }
    }

    #[rstest]
    #[case::very_close(Some(star(100, 60.0)), Climate::Molten)]
    #[case::close(Some(star(100, 120.0)), Climate::Hot)]
    #[case::just_right(Some(star(100, 240.0)), Climate::Temperate)]
    #[case::far_away(Some(star(100, 400.0)), Climate::Cold)]
    #[case::light_star(Some(star(50, 120.0)), Climate::Cold)]
    #[case::heavy_star(Some(star(200, 500.0)), Climate::Hot)]
    #[case::no_star(None, Climate::Cold)]
    fn climate_depends_on_the_star(
        #[case] star: Option<StarProperties>,
        #[case] expected: Climate,
    ) {
        assert_eq!(expected, Climate::new(star));
    }

    #[rstest]
    #[case::moon((0, 1_200), false)]
    #[case::mars((0, 10_700), true)]
    #[case::earth((1, 0), true)]
    fn only_heavy_planets_have_an_atmosphere(
        #[case] (earth_masses, fraction): (u16, u16),
        #[case] expected: bool,
    ) {
        let mass = EarthMass::from_earth_mass(earth_masses, fraction);
        let appearance = PlanetProperties {
            mass: CelestialMass::EarthMass(mass),
            ..planet(1, false, 240.0)
        }
        .appearance();

        assert_eq!(expected, appearance.atmosphere.w > 0.0);
        assert_eq!(expected, appearance.cloud_cover > 0.0);
        assert_eq!(expected, appearance.craters == 0.0);
    }

    #[test]
    fn planets_look_different_but_never_change() {
        for is_gas_giant in [false, true] {
            let planet = |seed| planet(seed, is_gas_giant, 240.0).appearance();
            assert_eq!(planet(1), planet(1));
            assert_ne!(planet(1), planet(2));
        }
    }

    #[rstest]
    fn all_planets_fit_into_the_limits_of_the_shader(
        #[values(false, true)] is_gas_giant: bool,
        #[values(60.0, 120.0, 240.0, 400.0)] distance: f32,
    ) {
        for seed in 0..200 {
            let appearance = planet(seed, is_gas_giant, distance).appearance();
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
