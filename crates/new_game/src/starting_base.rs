use crate::settings::StartingBase;
use bevy::log::warn;
use common::session_data::{ShipConfigId, StartingTemplates};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::polar_coordinates::PolarCoordinates;
use game_data::{
    CRYSTAL_ORE_ITEM_ID, DOCKING_MODULE_T0_ID, ENERGY_CELL_ITEM_ID, HYDROGEN_ITEM_ID,
    IRON_ORE_ITEM_ID, ItemId, REFINED_METALS_ITEM_ID, REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID, SILICA_ITEM_ID,
    SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID,
    SOLAR_PANELS_MODULE_T0_ID, STORAGE_MODULE_T0_ID, WAFER_ITEM_ID, WAFERS_PRODUCTION_MODULE_T0_ID,
    WAFERS_RECIPE_T0_ID,
};
use map_generation::MapGenerator;
use persistence::data::{
    AutoMineStateSaveData, InventorySaveData, ShipBehaviorSaveData, ShipSaveData, StationSaveData,
};
use serde::{Deserialize, Serialize};
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::{IndividualStationBuilder, StationBuilder};

/// How far ships are away from the star when the game starts.
const SHIP_CIRCLE: f32 = 60.0;
/// In a solar farm with the smallest size, which is more than enough to power all other stations of that size.
const SOLAR_PANELS: u32 = 4;

/// The ships players may start with. All of them use the templates everyone has, and already know what to do.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum StartingShip {
    Trader,
    IronMiner,
    CrystalMiner,
    Harvester,
    Builder,
}

impl StartingShip {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Trader => "Trader",
            Self::IronMiner => "Iron Miner",
            Self::CrystalMiner => "Crystal Miner",
            Self::Harvester => "Harvester",
            Self::Builder => "Builder",
        }
    }

    fn template(&self, templates: &StartingTemplates) -> ShipConfigId {
        match self {
            Self::Trader => templates.transporter,
            Self::IronMiner | Self::CrystalMiner => templates.miner,
            Self::Harvester => templates.harvester,
            Self::Builder => templates.builder,
        }
    }

    fn behavior(&self) -> ShipBehaviorSaveData {
        let mine = |mined_ore| ShipBehaviorSaveData::AutoMine {
            mined_ore,
            state: AutoMineStateSaveData::Mining,
        };
        match self {
            Self::Trader => ShipBehaviorSaveData::AutoTrade,
            Self::IronMiner => mine(IRON_ORE_ITEM_ID),
            Self::CrystalMiner => mine(CRYSTAL_ORE_ITEM_ID),
            Self::Harvester => ShipBehaviorSaveData::AutoHarvest {
                harvested_gas: HYDROGEN_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
            Self::Builder => ShipBehaviorSaveData::AutoConstruct,
        }
    }
}

/// The stations players may start with. All of them have some goods to start with.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum StartingStation {
    Forge,
    CrystalProcessor,
    WaferFab,
    Shipyard,
    /// Belongs next to a star.
    SolarFarm,
}

impl StartingStation {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Forge => "Forge",
            Self::CrystalProcessor => "Crystal Processor",
            Self::WaferFab => "Wafer Fab",
            Self::Shipyard => "Shipyard",
            Self::SolarFarm => "Solar Farm",
        }
    }

    /// What it means to choose more than one of them.
    pub fn description(&self) -> String {
        let modules = match self {
            Self::SolarFarm => format!("{SOLAR_PANELS} solar panels"),
            Self::Shipyard => "one shipyard module".to_string(),
            _ => "one production module".to_string(),
        };
        format!(
            "You start with a single one. The number is its size: each step adds {modules}, one storage and one docking bay."
        )
    }

    /// The larger it is, the more it has of everything, including storage and the goods to start with.
    fn equip(&self, station: &mut IndividualStationBuilder, size: u32) {
        let stock: &[(ItemId, u32)] = match self {
            Self::Forge => {
                station.with_production(
                    size,
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                    REFINED_METALS_RECIPE_T0_ID,
                );
                &[(IRON_ORE_ITEM_ID, 50), (REFINED_METALS_ITEM_ID, 200)]
            }
            Self::CrystalProcessor => {
                station.with_production(size, SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID);
                &[(CRYSTAL_ORE_ITEM_ID, 50), (SILICA_ITEM_ID, 200)]
            }
            Self::WaferFab => {
                station.with_production(size, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID);
                &[
                    (SILICA_ITEM_ID, 50),
                    (HYDROGEN_ITEM_ID, 50),
                    (WAFER_ITEM_ID, 100),
                ]
            }
            Self::Shipyard => {
                station.with_shipyard(size, SHIPYARD_MODULE_T0_ID);
                &[]
            }
            Self::SolarFarm => {
                station.with_production(
                    SOLAR_PANELS * size,
                    SOLAR_PANELS_MODULE_T0_ID,
                    SOLAR_ENERGY_RECIPE_T0_ID,
                );
                &[(ENERGY_CELL_ITEM_ID, 200)]
            }
        };
        station
            .with_storage(size, STORAGE_MODULE_T0_ID)
            .with_docking(size, DOCKING_MODULE_T0_ID);
        station.inventory = Some(InventorySaveData {
            items: stock.iter().map(|(id, x)| (*id, x * size)).collect(),
        });
    }
}

/// One of each kind. All of them are in the first sector, next to its star.
pub(crate) fn create_stations(
    map: &MapGenerator,
    base: &StartingBase,
    owner: PersistentFactionId,
) -> Vec<StationSaveData> {
    let mut stations: Vec<_> = base.stations.iter().filter(|(_, size)| *size > 0).collect();
    // The best position is reserved for whoever needs the light of the star
    stations.sort_by_key(|(kind, _)| *kind != StartingStation::SolarFarm);

    let mut positions = map.free_positions(map.starting_area().home).into_iter();
    let mut result = StationBuilder::default();
    for (kind, size) in stations {
        let Some(position) = positions.next() else {
            warn!("There's no space left for a {}", kind.name());
            continue;
        };
        kind.equip(result.add(position, kind.name(), owner), *size);
    }
    result.build().data
}

/// All of them start in a circle around the star.
pub(crate) fn create_ships(
    map: &MapGenerator,
    base: &StartingBase,
    owner: PersistentFactionId,
) -> Vec<ShipSaveData> {
    let templates = StartingTemplates::of(owner);
    let ships: Vec<_> = (base.ships.iter())
        .flat_map(|(kind, amount)| (1..=*amount).map(move |i| (kind, i)))
        .collect();

    let mut result = ShipBuilder::default();
    let angle_between_ships = std::f32::consts::TAU / ships.len() as f32;
    for (i, (kind, number)) in ships.into_iter().enumerate() {
        let angle = angle_between_ships * i as f32;
        let position = PolarCoordinates::new(SHIP_CIRCLE, angle.to_degrees());
        let position = LocalHexPosition::from_polar(map.starting_area().home, position);
        // Without any rotation, ships are facing upwards
        let rotation = angle - std::f32::consts::FRAC_PI_2;
        let name = format!("{} {number}", kind.name());
        let template = kind.template(&templates);
        result.add(template, position, rotation, name, kind.behavior(), owner);
    }
    result.build().data
}
