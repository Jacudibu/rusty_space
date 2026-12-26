use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

/// A Solar Mass equals about 332,946 Earth Masses, and a Stellar Mass is a hundredth of that.
const EARTH_MASSES_PER_STELLAR_MASS: f32 = 3329.46;

/// Enum to differentiate between different classes of mass.
#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum CelestialMass {
    /// Mass given as [SolarMass]
    SolarMass(SolarMass),
    /// Mass given as [EarthMass]
    EarthMass(EarthMass),
}

impl CelestialMass {
    /// This mass in Stellar Masses (0.01 Solar Masses), no matter which class it belongs to.
    /// Use this to compare masses or to do calculations with them.
    pub fn as_stellar_mass(&self) -> f32 {
        match self {
            CelestialMass::SolarMass(mass) => mass.inner() as f32,
            CelestialMass::EarthMass(mass) => mass.as_earth_mass() / EARTH_MASSES_PER_STELLAR_MASS,
        }
    }

    /// This mass in Earth Masses, no matter which class it belongs to.
    pub fn as_earth_mass(&self) -> f32 {
        match self {
            CelestialMass::SolarMass(mass) => mass.inner() as f32 * EARTH_MASSES_PER_STELLAR_MASS,
            CelestialMass::EarthMass(mass) => mass.as_earth_mass(),
        }
    }
}

impl Display for CelestialMass {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        // Dividing the integers with a higher precision results in a number without any rounding errors at its end
        let (amount, unit) = match self {
            CelestialMass::SolarMass(mass) => (f64::from(mass.inner()) / 100.0, "solar"),
            CelestialMass::EarthMass(mass) => (f64::from(mass.inner()) / 100_000.0, "earth"),
        };
        let plural = if amount == 1.0 { "" } else { "es" };
        write!(f, "{amount} {unit} mass{plural}")
    }
}

/// Solar Mass represented as integer.
/// Stellar Mass = 0.01 Solar Masses. The smallest stars are about 0.08 Solar Masses. For anything smaller than that, use [`EarthMass`].
/// The biggest known stars are 250 Solar Masses (with a theoretical maximum of 300 at the early stage of a universe)
/// Stellar black holes which might end up getting used in our simulation usually have only 3-100 Solar Masses
#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct SolarMass(u32);
impl SolarMass {
    pub fn from_solar_mass(solar_masses: u32, fraction: u8) -> Self {
        Self(solar_masses * 100 + fraction as u32)
    }

    pub fn as_solar_mass(&self) -> f32 {
        self.0 as f32 * 0.01
    }

    pub fn inner(&self) -> u32 {
        self.0
    }
}

/// Earth Mass represented as integer.
/// The smallest supported value is 0.00001 Earth Masses, which is small enough to fit dwarf planets like Pluto (0.0025) and Ceres (0.00015)
/// The highest depictable mass is 42949.67295, which equals 135 jupiter masses or ~0.13 Solar Masses. Use [`SolarMass`] for anything bigger.
#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct EarthMass(u32);
impl EarthMass {
    pub fn from_earth_mass(earth_masses: u16, fraction: u16) -> Self {
        Self(earth_masses as u32 * 100000 + fraction as u32)
    }

    pub fn as_earth_mass(&self) -> f32 {
        self.0 as f32 * 0.00001
    }

    pub fn inner(&self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)), 100.0)]
    #[case(CelestialMass::SolarMass(SolarMass::from_solar_mass(0, 8)), 8.0)]
    // About as heavy as the smallest stars
    #[case(CelestialMass::EarthMass(EarthMass::from_earth_mass(26_636, 0)), 8.0)]
    #[case(CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0)), 0.0003)]
    fn masses_can_be_compared_across_classes(#[case] mass: CelestialMass, #[case] expected: f32) {
        let result = mass.as_stellar_mass();
        assert!((result - expected).abs() < expected * 0.01, "{result}");

        let result = mass.as_earth_mass();
        let expected = expected * EARTH_MASSES_PER_STELLAR_MASS;
        assert!((result - expected).abs() < expected * 0.01, "{result}");
    }

    #[rstest]
    #[case(
        CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)),
        "1 solar mass"
    )]
    #[case(
        CelestialMass::SolarMass(SolarMass::from_solar_mass(0, 8)),
        "0.08 solar masses"
    )]
    #[case(
        CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0)),
        "1 earth mass"
    )]
    #[case(
        CelestialMass::EarthMass(EarthMass::from_earth_mass(317, 50_000)),
        "317.5 earth masses"
    )]
    #[case(
        CelestialMass::EarthMass(EarthMass::from_earth_mass(0, 15)),
        "0.00015 earth masses"
    )]
    fn masses_can_be_displayed(#[case] mass: CelestialMass, #[case] expected: &str) {
        assert_eq!(expected, mass.to_string());
    }
}
