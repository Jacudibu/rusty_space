use crate::types::celestial_mass::CelestialMass;
use bevy::math::ops;
use bevy::prelude::Component;
use game_data::{
    COLD_CLIMATE_ID, HOT_CLIMATE_ID, MOLTEN_CLIMATE_ID, PlanetClimateId, TEMPERATE_CLIMATE_ID,
};
use std::fmt::{Display, Formatter};

/// What's visible when looking at a planet or a gas giant from space.
///
/// It follows from things that never change, so there's no need to save it.
#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub enum PlanetSurface {
    /// Solid, and there's an atmosphere above it.
    WithAtmosphere(Climate),
    /// Solid, but the planet is too light for an atmosphere. So there's nothing but craters.
    WithoutAtmosphere(Climate),
    /// Gas giants don't have an actual surface.
    Gas(Climate),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Climate {
    /// Hot enough to melt rock
    Molten,
    /// Too hot for liquid water
    Hot,
    /// Just right for oceans
    Temperate,
    /// Everything is frozen
    Cold,
}

/// The star something orbits around.
#[derive(Copy, Clone, Debug)]
pub struct NearbyStar {
    pub mass: CelestialMass,
    pub distance: f32,
}

/// The distance at which a planet is as warm as earth, if its star is as heavy as the sun.
pub const EARTH_DISTANCE: f32 = 240.0;
/// How warm earth would be without its atmosphere, in Kelvin.
const EARTH_TEMPERATURE: f32 = 278.0;
/// Lighter planets can't hold on to an atmosphere. Mars is right at the edge, it only has a very thin one.
const MIN_MASS_FOR_ATMOSPHERE: f32 = 0.1;

impl PlanetSurface {
    pub fn of_planet(mass: CelestialMass, star: Option<NearbyStar>) -> Self {
        let climate = Climate::new(star);
        if mass.as_earth_mass() < MIN_MASS_FOR_ATMOSPHERE {
            Self::WithoutAtmosphere(climate)
        } else {
            Self::WithAtmosphere(climate)
        }
    }

    pub fn climate(&self) -> Climate {
        match self {
            Self::WithAtmosphere(x) | Self::WithoutAtmosphere(x) | Self::Gas(x) => *x,
        }
    }

    pub fn of_gas_giant(star: Option<NearbyStar>) -> Self {
        Self::Gas(Climate::new(star))
    }
}

impl Climate {
    pub const ALL: [Self; 4] = [Self::Molten, Self::Hot, Self::Temperate, Self::Cold];

    /// What players call planets like that, as in "ocean planet".
    pub fn kind_of_planet(&self) -> &'static str {
        match self {
            Self::Molten => "lava",
            Self::Hot => "desert",
            Self::Temperate => "ocean",
            Self::Cold => "ice",
        }
    }

    /// Its entry in the data files.
    pub fn id(&self) -> PlanetClimateId {
        match self {
            Self::Molten => MOLTEN_CLIMATE_ID,
            Self::Hot => HOT_CLIMATE_ID,
            Self::Temperate => TEMPERATE_CLIMATE_ID,
            Self::Cold => COLD_CLIMATE_ID,
        }
    }

    pub fn new(star: Option<NearbyStar>) -> Self {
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

impl NearbyStar {
    /// Stars get a lot brighter the heavier they are.
    const BRIGHTNESS_EXPONENT: f32 = 3.5;

    /// In Kelvin.
    fn temperature_of_planet(&self) -> f32 {
        EARTH_TEMPERATURE * ops::powf(self.brightness(), 0.25) / self.relative_distance().sqrt()
    }

    /// Compared to earth, and as extreme as in reality.
    pub(crate) fn sunlight(&self) -> f32 {
        let distance = self.relative_distance();
        self.brightness() / (distance * distance)
    }

    /// Compared to the sun.
    fn brightness(&self) -> f32 {
        let solar_masses = self.mass.as_stellar_mass() * 0.01;
        ops::powf(solar_masses, Self::BRIGHTNESS_EXPONENT)
    }

    /// How heavy a star needs to be for this brightness, both compared to the sun.
    pub fn mass_for_brightness(brightness: f32) -> f32 {
        ops::powf(brightness, 1.0 / Self::BRIGHTNESS_EXPONENT)
    }

    /// Compared to earth.
    fn relative_distance(&self) -> f32 {
        self.distance.max(1.0) / EARTH_DISTANCE
    }
}

impl Display for PlanetSurface {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::WithAtmosphere(Climate::Molten) => "Lava",
            Self::WithAtmosphere(Climate::Hot) => "Desert",
            Self::WithAtmosphere(Climate::Temperate) => "Oceans",
            Self::WithAtmosphere(Climate::Cold) => "Ice",
            Self::WithoutAtmosphere(Climate::Molten | Climate::Hot) => "Burnt rock",
            Self::WithoutAtmosphere(Climate::Temperate) => "Rock",
            Self::WithoutAtmosphere(Climate::Cold) => "Icy rock",
            Self::Gas(Climate::Molten | Climate::Hot) => "Hot gas",
            Self::Gas(Climate::Temperate) => "Mild gas",
            Self::Gas(Climate::Cold) => "Cold gas",
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::celestial_mass::{EarthMass, SolarMass};
    use rstest::rstest;

    fn star(percent_of_solar_mass: u32, distance: f32) -> Option<NearbyStar> {
        let (whole, fraction) = (percent_of_solar_mass / 100, percent_of_solar_mass % 100);
        Some(NearbyStar {
            mass: CelestialMass::SolarMass(SolarMass::from_solar_mass(whole, fraction as u8)),
            distance,
        })
    }

    #[rstest]
    #[case::very_close(star(100, 60.0), Climate::Molten)]
    #[case::close(star(100, 120.0), Climate::Hot)]
    #[case::just_right(star(100, 240.0), Climate::Temperate)]
    #[case::far_away(star(100, 400.0), Climate::Cold)]
    #[case::light_star(star(50, 120.0), Climate::Cold)]
    #[case::heavy_star(star(200, 500.0), Climate::Hot)]
    #[case::no_star(None, Climate::Cold)]
    fn climate_depends_on_the_star(#[case] star: Option<NearbyStar>, #[case] expected: Climate) {
        assert_eq!(expected, Climate::new(star));
        assert_eq!(
            PlanetSurface::Gas(expected),
            PlanetSurface::of_gas_giant(star)
        );
    }

    #[rstest]
    #[case::moon((0, 1_200), "Rock")]
    #[case::mars((0, 10_700), "Oceans")]
    #[case::earth((1, 0), "Oceans")]
    fn only_heavy_planets_have_an_atmosphere(
        #[case] (earth_masses, fraction): (u16, u16),
        #[case] expected: &str,
    ) {
        let mass = CelestialMass::EarthMass(EarthMass::from_earth_mass(earth_masses, fraction));
        let surface = PlanetSurface::of_planet(mass, star(100, 240.0));
        assert_eq!(expected, surface.to_string());
    }
}
