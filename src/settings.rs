use bevy::prelude::Resource;

pub const USAGE: &str =
    "Usage: rusty_space [--slow-loading] [--stress-test] [--<setting> <value>]...

Settings:
    --trade-ships <amount>
    --mining-ships <amount>             per material
    --harvesting-ships <amount>
    --construction-ships <amount>
    --asteroids-per-sector <amount>
    --storage-modules <amount>          per station

    --slow-loading                      Every step of loading takes at least two seconds,
                                        to have a closer look at the loading screen.
    --stress-test                       Lots of ships, best used with a release build.
                                        Settings after this one take precedence.";

/// Determines the size of the test universe, and how long it takes to load it.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    pub trade_ships: u32,
    pub mining_ships: u32,
    pub harvesting_ships: u32,
    pub construction_ships: u32,
    pub asteroids_per_sector: usize,
    /// Per station. Lower values here mean ships will spread out more when buying / selling things, but also come to a halt much sooner,
    /// as prices reach an equilibrium and resource consumption just isn't high enough yet.
    pub storage_modules: u32,
    /// To have a closer look at the loading screen.
    pub slow_loading: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            trade_ships: 20,
            mining_ships: 20,
            harvesting_ships: 20,
            construction_ships: 20,
            asteroids_per_sector: 400,
            storage_modules: 2,
            slow_loading: false,
        }
    }
}

impl Settings {
    fn stress_test() -> Self {
        Self {
            trade_ships: 200_000,
            storage_modules: 1_560,
            ..Default::default()
        }
    }

    /// Parses command line arguments.
    ///
    /// # Returns
    /// A message for the user in case there's something wrong with them.
    pub fn from_arguments(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut result = Self::default();

        while let Some(name) = arguments.next() {
            let mut parse_value = || {
                let value = arguments
                    .next()
                    .ok_or_else(|| format!("{name} requires a value"))?;
                value
                    .parse::<u32>()
                    .map_err(|_| format!("'{value}' is not a valid number for {name}"))
            };

            match name.as_str() {
                "--stress-test" => {
                    result = Self {
                        slow_loading: result.slow_loading,
                        ..Self::stress_test()
                    }
                }
                "--slow-loading" => result.slow_loading = true,
                "--trade-ships" => result.trade_ships = parse_value()?,
                "--mining-ships" => result.mining_ships = parse_value()?,
                "--harvesting-ships" => result.harvesting_ships = parse_value()?,
                "--construction-ships" => result.construction_ships = parse_value()?,
                "--asteroids-per-sector" => result.asteroids_per_sector = parse_value()? as usize,
                "--storage-modules" => result.storage_modules = parse_value()?,
                _ => return Err(format!("Unknown setting: {name}")),
            }
        }

        Ok(result)
    }

    pub fn total_ships(&self) -> u32 {
        const MINED_MATERIALS: u32 = 2;

        self.trade_ships
            + self.mining_ships * MINED_MATERIALS
            + self.harvesting_ships
            + self.construction_ships
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Settings, String> {
        Settings::from_arguments(arguments.iter().map(|x| x.to_string()))
    }

    #[test]
    fn no_arguments_result_in_default_settings() {
        assert_eq!(Ok(Settings::default()), parse(&[]));
    }

    #[test]
    fn stress_test_can_be_adjusted() {
        let settings = parse(&["--stress-test", "--trade-ships", "1000"]).unwrap();
        assert_eq!(1000, settings.trade_ships);
        assert_eq!(
            Settings::stress_test().storage_modules,
            settings.storage_modules
        );
    }

    #[test]
    fn slow_loading_works_with_and_without_stress_test() {
        assert!(!parse(&["--stress-test"]).unwrap().slow_loading);
        assert!(parse(&["--slow-loading"]).unwrap().slow_loading);
        assert_eq!(
            parse(&["--stress-test", "--slow-loading"]),
            parse(&["--slow-loading", "--stress-test"])
        );
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(parse(&["--trade-ships"]).is_err());
        assert!(parse(&["--trade-ships", "many"]).is_err());
        assert!(parse(&["--trade-shps", "5"]).is_err());
    }
}
