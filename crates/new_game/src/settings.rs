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

impl Default for StartingBase {
    /// One of everything we need to build ships, and enough of those to open the first gates.
    fn default() -> Self {
        Self {
            ships: vec![
                (StartingShip::Trader, 4),
                (StartingShip::IronMiner, 3),
                (StartingShip::CrystalMiner, 2),
                (StartingShip::Harvester, 2),
                (StartingShip::Builder, 1),
            ],
            stations: vec![
                (StartingStation::Forge, 1),
                (StartingStation::CrystalProcessor, 1),
                (StartingStation::WaferFab, 1),
                (StartingStation::Shipyard, 1),
                (StartingStation::SolarFarm, 1),
            ],
        }
    }
}
