use crate::types::celestial_mass::CelestialMass;
use std::fmt::{Display, Formatter};

/// How astronomers sort stars by their temperature, which depends on the mass for as long as they are burning hydrogen.
/// See <https://en.wikipedia.org/wiki/Stellar_classification#Harvard_spectral_classification>
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SpectralClass {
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
    pub fn new(mass: CelestialMass) -> Self {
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
}

impl Display for SpectralClass {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::O => "O (blue)",
            Self::B => "B (light blue)",
            Self::A => "A (white)",
            Self::F => "F (pale yellow)",
            Self::G => "G (yellow)",
            Self::K => "K (orange)",
            Self::M => "M (red)",
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::celestial_mass::SolarMass;
    use rstest::rstest;

    #[rstest]
    #[case::proxima_centauri((0, 12), SpectralClass::M)]
    #[case::cygni_61((0, 70), SpectralClass::K)]
    #[case::sun((1, 0), SpectralClass::G)]
    #[case::upsilon_andromedae((1, 30), SpectralClass::F)]
    #[case::sirius((2, 6), SpectralClass::A)]
    #[case::regulus((3, 80), SpectralClass::B)]
    #[case::theta_orionis((33, 0), SpectralClass::O)]
    fn heavy_stars_are_hotter(
        #[case] (solar_masses, fraction): (u32, u8),
        #[case] expected: SpectralClass,
    ) {
        let mass = SolarMass::from_solar_mass(solar_masses, fraction);
        assert_eq!(expected, SpectralClass::new(CelestialMass::SolarMass(mass)));
    }
}
