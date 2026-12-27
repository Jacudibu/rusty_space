use crate::settings::{MAX_STATIONS_PER_KIND, StartingBase};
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
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::{IndividualStationBuilder, StationBuilder};

/// How far ships are away from the generator when the game starts.
const SHIP_CIRCLE: f32 = 60.0;

/// The ships players may start with. All of them use the templates everyone has, and already know what to do.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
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
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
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

    fn equip(&self, station: &mut IndividualStationBuilder) {
        let stock: &[(ItemId, u32)] = match self {
            Self::Forge => {
                station.with_production(
                    1,
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                    REFINED_METALS_RECIPE_T0_ID,
                );
                &[(IRON_ORE_ITEM_ID, 50), (REFINED_METALS_ITEM_ID, 200)]
            }
            Self::CrystalProcessor => {
                station.with_production(1, SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID);
                &[(CRYSTAL_ORE_ITEM_ID, 50), (SILICA_ITEM_ID, 200)]
            }
            Self::WaferFab => {
                station.with_production(1, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID);
                &[
                    (SILICA_ITEM_ID, 50),
                    (HYDROGEN_ITEM_ID, 50),
                    (WAFER_ITEM_ID, 100),
                ]
            }
            Self::Shipyard => {
                station.with_shipyard(1, SHIPYARD_MODULE_T0_ID);
                &[]
            }
            // More than enough to power everything else
            Self::SolarFarm => {
                station.with_production(4, SOLAR_PANELS_MODULE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID);
                &[(ENERGY_CELL_ITEM_ID, 200)]
            }
        };
        station
            .with_storage(1, STORAGE_MODULE_T0_ID)
            .with_docking(1, DOCKING_MODULE_T0_ID);
        station.inventory = Some(InventorySaveData {
            items: stock.into(),
        });
    }
}

/// Most stations are in the first sector. If there isn't enough space, the remaining ones end up next to the star.
pub(crate) fn create_stations(
    map: &MapGenerator,
    base: &StartingBase,
    owner: PersistentFactionId,
) -> Vec<StationSaveData> {
    let area = map.starting_area();
    let mut at_home = map.free_positions(area.home).into_iter();
    let mut at_star = map.free_positions(area.star_system).into_iter();
    let amount_of = |station| {
        let amounts = base.stations.iter();
        let mut amounts = amounts.filter(|(kind, _)| *kind == station);
        amounts.next().map_or(0, |(_, amount)| *amount)
    };

    // The best positions next to the star are reserved for whoever isn't able to go anywhere else
    let reserved = amount_of(StartingStation::SolarFarm).min(MAX_STATIONS_PER_KIND) as usize;
    let mut for_solar_farms = at_star
        .by_ref()
        .take(reserved)
        .collect::<Vec<_>>()
        .into_iter();

    let mut result = StationBuilder::default();
    // One of each before there's a second one, so that the most important ones always get the best positions
    for i in 1..=MAX_STATIONS_PER_KIND {
        for (kind, amount) in base.stations.iter().filter(|(_, amount)| i <= *amount) {
            let position = match kind {
                StartingStation::SolarFarm => for_solar_farms.next(),
                _ => at_home.next().or_else(|| at_star.next()),
            };
            let Some(position) = position else {
                warn!("There's no space left for another {}", kind.name());
                continue;
            };
            let name = if *amount == 1 {
                kind.name().to_string()
            } else {
                format!("{} {i}", kind.name())
            };
            kind.equip(result.add(position, name, owner));
        }
    }
    result.build().data
}

/// All of them start in a circle around the generator.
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
