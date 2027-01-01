use crate::starting_base::{StartingShip, StartingStation};
use common::types::map_settings::MapSettings;
use serde::{Deserialize, Serialize};

/// How many times a station might contain all of [its modules](StartingStation).
pub const MAX_STATION_SIZE: u32 = 10;

/// More than enough to find out how many of them your computer is able to handle.
pub const MAX_SHIPS_PER_KIND: u32 = 1000;

/// Everything players are able to decide before a game starts. Nothing in here can be changed later on.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGameSettings {
    /// The same number always leads to the same map, at least for as long as the settings are the same as well.
    pub seed: u64,
    pub map: MapSettings,
    pub base: StartingBase,
}

/// What's already there when the game starts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StartingBase {
    /// Up to [MAX_SHIPS_PER_KIND] of each.
    pub ships: Vec<(StartingShip, u32)>,
    /// There's only one of each kind, with this many times the usual modules. Up to [MAX_STATION_SIZE], and there's none if
    /// it's 0.
    pub stations: Vec<(StartingStation, u32)>,
}

impl StartingBase {
    /// Stations only work in a sector with an owner, so nobody has to claim it first if there are any.
    pub fn has_stations(&self) -> bool {
        self.stations.iter().any(|(_, size)| *size > 0)
    }
}

impl Default for StartingBase {
    /// Almost nothing. Everything else has to be built by the players, with the help of their
    /// [planet](crate::starting_base::create_colony).
    fn default() -> Self {
        Self {
            ships: vec![
                (StartingShip::Trader, 1),
                (StartingShip::IronMiner, 1),
                (StartingShip::CrystalMiner, 0),
                (StartingShip::Harvester, 0),
                (StartingShip::Builder, 1),
            ],
            stations: vec![
                (StartingStation::Forge, 0),
                (StartingStation::CrystalProcessor, 0),
                (StartingStation::WaferFab, 0),
                (StartingStation::Shipyard, 0),
                (StartingStation::SolarFarm, 0),
            ],
        }
    }
}
