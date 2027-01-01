use bevy::prelude::Resource;
use multiplayer::{DEFAULT_PORT, MultiplayerCommand, parse_address};
use std::str::FromStr;

pub const USAGE: &str = "Usage: rusty_space [--seed <number>] [--host [port]] [--join <address>]
                   [--name <name>] [--slow-loading]
                   [--test-universe] [--test-colonies] [--test-war [ships]]
                   [--stress-test]
                   [--<setting> <value>]...

Without any of these, the game starts in its main menu.

    --seed <number>                     Starts right away, with the default settings.
                                        The same number always leads to the same map.
    --slow-loading                      Every step of loading takes at least two seconds,
                                        to have a closer look at the loading screen.

Multiplayer:
    --host [port]                       Starts right away, and lets others join.
                                        Uses port 24550 by default.
    --join <address>                    Joins right away. That's the IP address of the host,
                                        with or without a port.
    --name <name>                       What everyone else calls you. Uses the last one by default.

Test universes:
    --test-universe                     A small one that's always the same, and already running.
                                        That's also what you get for all of these:
    --trade-ships <amount>
    --mining-ships <amount>             per material
    --harvesting-ships <amount>         per gas
    --construction-ships <amount>
    --asteroids-per-sector <amount>
    --storage-modules <amount>          per station
    --test-colonies                     One huge solar system with every kind of planet, and stations
                                        that produce everything. Good to try out colonies.
                                        Settings after this one take precedence.
    --test-war [ships]                  Two factions clash in one large sector. That's how many ships
                                        each of them has, 200 by default.
    --stress-test                       Lots of ships, best used with a release build.
                                        Settings after this one take precedence.";

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum UniverseKind {
    /// Without a seed, it's a new map every time.
    Random {
        seed: Option<u64>,
    },
    Test,
    TestColonies,
    TestWar,
}

/// Everything that can be changed with command line arguments. The amounts are only used by the test universes.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    /// What we start with. If it's missing, players choose it in the main menu.
    pub first_universe: Option<UniverseKind>,
    pub trade_ships: u32,
    pub mining_ships: u32,
    pub harvesting_ships: u32,
    pub construction_ships: u32,
    /// Per faction.
    pub warships: u32,
    pub asteroids_per_sector: u32,
    /// Per station. Lower values here mean ships will spread out more when buying / selling things, but also come to a halt much sooner,
    /// as prices reach an equilibrium and resource consumption just isn't high enough yet.
    pub storage_modules: u32,
    /// To have a closer look at the loading screen.
    pub slow_loading: bool,
    /// Executed as soon as that's possible.
    pub multiplayer: Option<MultiplayerCommand>,
    /// What everyone else calls us. If it's missing, we use the last one that was entered in the menu.
    pub player_name: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            first_universe: None,
            trade_ships: 20,
            mining_ships: 20,
            harvesting_ships: 20,
            construction_ships: 20,
            warships: 200,
            asteroids_per_sector: 400,
            storage_modules: 2,
            slow_loading: false,
            multiplayer: None,
            player_name: None,
        }
    }
}

impl Settings {
    fn stress_test() -> Self {
        Self {
            first_universe: Some(UniverseKind::Test),
            trade_ships: 200_000,
            storage_modules: 1_560,
            ..Default::default()
        }
    }

    pub fn test_colonies() -> Self {
        Self {
            first_universe: Some(UniverseKind::TestColonies),
            trade_ships: 200,
            asteroids_per_sector: 1_200,
            ..Default::default()
        }
    }

    /// Parses command line arguments.
    ///
    /// # Returns
    /// A message for the user in case there's something wrong with them.
    pub fn from_arguments(arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut result = Self::default();
        let mut seed = None;
        let mut arguments = arguments.peekable();

        while let Some(name) = arguments.next() {
            let mut parse_value = || {
                // There are no other universes with settings for any of the amounts
                result.first_universe.get_or_insert(UniverseKind::Test);
                parse_number::<u32>(&name, arguments.next())
            };

            match name.as_str() {
                "--stress-test" | "--test-colonies" => {
                    let amounts = match name.as_str() {
                        "--stress-test" => Self::stress_test(),
                        _ => Self::test_colonies(),
                    };
                    result = Self {
                        slow_loading: result.slow_loading,
                        multiplayer: result.multiplayer,
                        player_name: result.player_name,
                        ..amounts
                    }
                }
                "--test-universe" => result.first_universe = Some(UniverseKind::Test),
                "--test-war" => {
                    result.first_universe = Some(UniverseKind::TestWar);
                    if let Some(ships) = arguments.next_if(|x| !x.starts_with("--")) {
                        result.warships = parse_number(&name, Some(ships))?;
                    }
                }
                "--seed" => seed = Some(parse_number(&name, arguments.next())?),
                "--slow-loading" => result.slow_loading = true,
                "--host" => {
                    let port = match arguments.next_if(|x| !x.starts_with("--")) {
                        Some(port) => port
                            .parse()
                            .map_err(|_| format!("'{port}' is not a valid port"))?,
                        None => DEFAULT_PORT,
                    };
                    result.multiplayer = Some(MultiplayerCommand::Host { port });
                }
                "--join" => {
                    let address = arguments.next().ok_or("--join requires an address")?;
                    result.multiplayer = Some(MultiplayerCommand::Join(parse_address(&address)?));
                }
                "--name" => {
                    result.player_name = Some(arguments.next().ok_or("--name requires a value")?);
                }
                "--trade-ships" => result.trade_ships = parse_value()?,
                "--mining-ships" => result.mining_ships = parse_value()?,
                "--harvesting-ships" => result.harvesting_ships = parse_value()?,
                "--construction-ships" => result.construction_ships = parse_value()?,
                "--asteroids-per-sector" => result.asteroids_per_sector = parse_value()?,
                "--storage-modules" => result.storage_modules = parse_value()?,
                _ => return Err(format!("Unknown setting: {name}")),
            }
        }

        let needs_universe = matches!(result.multiplayer, Some(MultiplayerCommand::Host { .. }));
        if seed.is_some() && result.first_universe.is_some() {
            return Err("Test universes are always the same, no matter which --seed".into());
        } else if seed.is_some() || (needs_universe && result.first_universe.is_none()) {
            result.first_universe = Some(UniverseKind::Random { seed });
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

fn parse_number<T: FromStr>(name: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{name} requires a value"))?;
    value
        .parse()
        .map_err(|_| format!("'{value}' is not a valid number for {name}"))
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
    fn some_arguments_skip_the_main_menu() {
        let first_universe = |arguments: &[&str]| parse(arguments).unwrap().first_universe;
        let random = |seed| Some(UniverseKind::Random { seed });
        let test = Some(UniverseKind::Test);

        assert_eq!(None, first_universe(&[]));
        assert_eq!(None, first_universe(&["--name", "Anna", "--slow-loading"]));
        assert_eq!(None, first_universe(&["--join", "127.0.0.1"]));
        assert_eq!(random(Some(123)), first_universe(&["--seed", "123"]));
        assert_eq!(random(None), first_universe(&["--host"]));
        assert_eq!(
            random(Some(123)),
            first_universe(&["--host", "--seed", "123"])
        );
        assert_eq!(test, first_universe(&["--test-universe"]));
        assert_eq!(test, first_universe(&["--test-universe", "--host"]));
        assert_eq!(test, first_universe(&["--trade-ships", "5"]));
        assert_eq!(test, first_universe(&["--stress-test"]));

        let colonies = Some(UniverseKind::TestColonies);
        assert_eq!(colonies, first_universe(&["--test-colonies"]));
        assert_eq!(
            colonies,
            first_universe(&["--test-colonies", "--trade-ships", "5"])
        );
        let war = Some(UniverseKind::TestWar);
        assert_eq!(war, first_universe(&["--test-war", "--host"]));
    }

    #[test]
    fn wars_have_any_number_of_ships() {
        let warships = |arguments: &[&str]| parse(arguments).unwrap().warships;
        assert_eq!(Settings::default().warships, warships(&["--test-war"]));
        assert_eq!(1_000, warships(&["--test-war", "1000"]));
        assert_eq!(20, warships(&["--test-war", "20", "--host"]));
        assert!(parse(&["--test-war", "many"]).is_err());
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
    fn games_can_be_hosted_and_joined() {
        for (arguments, port) in [
            (vec!["--host"], DEFAULT_PORT),
            (vec!["--host", "1234"], 1234),
            (vec!["--host", "--slow-loading"], DEFAULT_PORT),
            (vec!["--host", "1234", "--stress-test"], 1234),
        ] {
            let command = parse(&arguments).unwrap().multiplayer;
            assert_eq!(Some(MultiplayerCommand::Host { port }), command);
        }

        let command = parse(&["--join", "127.0.0.1"]).unwrap().multiplayer;
        let address = ([127, 0, 0, 1], DEFAULT_PORT).into();
        assert_eq!(Some(MultiplayerCommand::Join(address)), command);

        assert!(USAGE.contains(&DEFAULT_PORT.to_string()));
    }

    #[test]
    fn players_have_a_name() {
        for arguments in [
            ["--name", "Anna", "--host"],
            ["--host", "--name", "Anna"],
            ["--name", "Anna", "--stress-test"],
        ] {
            let settings = parse(&arguments).unwrap();
            assert_eq!(Some("Anna"), settings.player_name.as_deref());
        }
        assert!(parse(&["--name"]).is_err());
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(parse(&["--host", "everyone"]).is_err());
        assert!(parse(&["--join"]).is_err());
        assert!(parse(&["--join", "my friend"]).is_err());
        assert!(parse(&["--trade-ships"]).is_err());
        assert!(parse(&["--trade-ships", "many"]).is_err());
        assert!(parse(&["--trade-shps", "5"]).is_err());
        assert!(parse(&["--seed"]).is_err());
        assert!(parse(&["--seed", "-1"]).is_err());
        assert!(parse(&["--seed", "123", "--test-universe"]).is_err());
        assert!(parse(&["--test-colonies", "--seed", "123"]).is_err());
        assert!(parse(&["--trade-ships", "5", "--seed", "123"]).is_err());
    }
}
