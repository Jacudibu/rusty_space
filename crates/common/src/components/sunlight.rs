use crate::components::NearbyStar;
use bevy::math::ops;
use bevy::prelude::Component;
use game_data::{Milliseconds, ProductionModuleData};
use std::fmt::{Display, Formatter};

/// How much light there is to make energy cells out of. Everything that orbits around a star has it.
///
/// It follows from things that never change, so there's no need to save it.
#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct Sunlight {
    /// Earth gets 100 percent.
    percent: u32,
}

impl Sunlight {
    const MIN: f32 = 1.0;
    const MAX: f32 = 800.0;

    /// Real stars would go from almost nothing to 16,000 %. That's far too much for a game, so these make the differences
    /// smaller. There's one for everything that's darker than on earth, and another one for everything that's brighter.
    const DARK_EXPONENT: f32 = 0.7;
    const BRIGHT_EXPONENT: f32 = 0.4;

    pub fn new(star: NearbyStar) -> Self {
        let real_sunlight = star.sunlight();
        let exponent = if real_sunlight < 1.0 {
            Self::DARK_EXPONENT
        } else {
            Self::BRIGHT_EXPONENT
        };
        let percent = 100.0 * ops::powf(real_sunlight, exponent);
        Self {
            percent: percent.round().clamp(Self::MIN, Self::MAX) as u32,
        }
    }

    pub fn percent(&self) -> u32 {
        self.percent
    }

    /// How fast this module works over there, in percent. Only solar panels care about sunlight.
    pub fn speed_of(module: &ProductionModuleData, sunlight: Option<&Self>) -> u32 {
        match sunlight {
            Some(sunlight) if module.requires_star => sunlight.percent,
            _ => 100,
        }
    }

    /// How long something takes at a speed in percent.
    pub fn duration_at(speed: u32, duration: Milliseconds) -> Milliseconds {
        duration * 100 / Milliseconds::from(speed.max(1))
    }
}

impl Display for Sunlight {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} %", self.percent)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::celestial_mass::{CelestialMass, SolarMass};
    use rstest::rstest;

    fn sunlight(percent_of_solar_mass: u32, distance: f32) -> u32 {
        let (whole, fraction) = (percent_of_solar_mass / 100, percent_of_solar_mass % 100);
        let mass = SolarMass::from_solar_mass(whole, fraction as u8);
        let mass = CelestialMass::SolarMass(mass);
        Sunlight::new(NearbyStar { mass, distance }).percent()
    }

    /// These are the ones in `docs/design/items_and_progression.md`.
    #[rstest]
    #[case::earth(100, 240.0, 100)]
    #[case::close(100, 130.0, 163)]
    #[case::far_away(100, 390.0, 51)]
    #[case::dim_and_close(20, 130.0, 5)]
    #[case::dim_and_far_away(20, 390.0, 1)]
    #[case::bright_and_close(300, 130.0, 760)]
    #[case::bright_and_far_away(300, 390.0, 316)]
    #[case::never_completely_dark(20, 910.0, 1)]
    #[case::there_is_a_limit(1600, 130.0, 800)]
    #[case::inside_of_the_star(100, 0.0, 800)]
    fn depends_on_the_star(#[case] mass: u32, #[case] distance: f32, #[case] expected: u32) {
        assert_eq!(expected, sunlight(mass, distance));
    }

    #[rstest]
    #[case::normal(100, 30_000)]
    #[case::bright(800, 3_750)]
    #[case::dark(1, 3_000_000)]
    fn less_light_takes_longer(#[case] speed: u32, #[case] expected: Milliseconds) {
        assert_eq!(expected, Sunlight::duration_at(speed, 30_000));
    }
}
