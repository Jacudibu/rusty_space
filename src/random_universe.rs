//! A random map, and a small base that's just big enough to grow on its own.

use bevy::ecs::system::SystemState;
use bevy::prelude::World;
use common::session_data::StartingTemplates;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::polar_coordinates::PolarCoordinates;
use game_data::{
    CRYSTAL_ORE_ITEM_ID, DOCKING_MODULE_ID, ENERGY_CELL_ITEM_ID, HYDROGEN_ITEM_ID,
    IRON_ORE_ITEM_ID, ItemId, MOCK_SHIPYARD_MODULE_ID, REFINED_METALS_ITEM_ID,
    REFINED_METALS_PRODUCTION_MODULE_ID, REFINED_METALS_RECIPE_ID, SILICA_ITEM_ID,
    SILICA_PRODUCTION_MODULE_ID, SILICA_RECIPE_ID, SOLAR_ENERGY_RECIPE_ID, SOLAR_PANELS_MODULE_ID,
    STORAGE_MODULE_ID, WAFER_ITEM_ID, WAFERS_PRODUCTION_MODULE_ID, WAFERS_RECIPE_ID,
};
use hexx::Hex;
use map_generation::MapGenerator;
use persistence::data::{
    AutoMineStateSaveData, InventorySaveData, SaveDataCollection, ShipBehaviorSaveData,
    ShipSaveData, StationSaveData,
};
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::{IndividualStationBuilder, StationBuilder};

/// Needs a [UniverseSeed](common::types::universe_seed::UniverseSeed), which determines everything else.
pub fn create(world: &mut World, player_faction: PersistentFactionId) {
    let mut state = SystemState::<MapGenerator>::new(world);
    let map = state
        .get(world)
        .expect("Everything required to generate a map should be there by now");
    let area = map.starting_area();
    let solar_farm = map
        .free_position_in_star_system(area.star_system)
        .expect("There should be a star next to the first sector");

    let stations = create_stations(player_faction, area.home, solar_farm);
    let ships = create_ships(player_faction, area.home);
    // The builders have their own ids
    let mut next_ids = NextPersistentIds::after_building_universe();
    let start = map.create_start(player_faction, &mut next_ids);

    world.insert_resource(SaveDataCollection {
        data: start.sectors,
    });
    world.insert_resource(SaveDataCollection {
        data: start.gate_pairs,
    });
    world.insert_resource(SaveDataCollection {
        data: start.unexplored_gates,
    });
    world.insert_resource(stations);
    world.insert_resource(ships);
    world.insert_resource(next_ids);
}

/// One of everything we need to build ships, and more than enough energy cells to power all of it.
fn create_stations(
    owner: PersistentFactionId,
    home: Hex,
    solar_farm: LocalHexPosition,
) -> SaveDataCollection<StationSaveData> {
    let mut result = StationBuilder::default();
    // The generator is right in the center, and all gates are further away
    let at_home = |angle| LocalHexPosition::from_polar(home, PolarCoordinates::new(200.0, angle));

    let forge = result.add(at_home(45.0), "Forge", owner).with_production(
        1,
        REFINED_METALS_PRODUCTION_MODULE_ID,
        REFINED_METALS_RECIPE_ID,
    );
    equip(
        forge,
        &[(IRON_ORE_ITEM_ID, 50), (REFINED_METALS_ITEM_ID, 200)],
    );

    let crystal_processor = result
        .add(at_home(135.0), "Crystal Processor", owner)
        .with_production(1, SILICA_PRODUCTION_MODULE_ID, SILICA_RECIPE_ID);
    equip(
        crystal_processor,
        &[(CRYSTAL_ORE_ITEM_ID, 50), (SILICA_ITEM_ID, 200)],
    );

    let wafer_fab = result
        .add(at_home(225.0), "Wafer Fab", owner)
        .with_production(1, WAFERS_PRODUCTION_MODULE_ID, WAFERS_RECIPE_ID);
    equip(
        wafer_fab,
        &[
            (SILICA_ITEM_ID, 50),
            (HYDROGEN_ITEM_ID, 50),
            (WAFER_ITEM_ID, 100),
        ],
    );

    let shipyard = result
        .add(at_home(315.0), "Shipyard", owner)
        .with_shipyard(1, MOCK_SHIPYARD_MODULE_ID);
    equip(shipyard, &[]);

    let solar_farm = result.add(solar_farm, "Solar Farm", owner).with_production(
        4,
        SOLAR_PANELS_MODULE_ID,
        SOLAR_ENERGY_RECIPE_ID,
    );
    equip(solar_farm, &[(ENERGY_CELL_ITEM_ID, 200)]);

    result.build()
}

fn equip(station: &mut IndividualStationBuilder, stock: &[(ItemId, u32)]) {
    station
        .with_storage(1, STORAGE_MODULE_ID)
        .with_docking(1, DOCKING_MODULE_ID);
    station.inventory = Some(InventorySaveData {
        items: stock.into(),
    });
}

fn create_ships(owner: PersistentFactionId, home: Hex) -> SaveDataCollection<ShipSaveData> {
    let templates = StartingTemplates::of(owner);
    let mine = |mined_ore| ShipBehaviorSaveData::AutoMine {
        mined_ore,
        state: AutoMineStateSaveData::Mining,
    };
    let harvest = |harvested_gas| ShipBehaviorSaveData::AutoHarvest {
        harvested_gas,
        state: AutoMineStateSaveData::Mining,
    };

    let ships = [
        (
            4,
            "Trader",
            templates.transporter,
            ShipBehaviorSaveData::AutoTrade,
        ),
        (3, "Iron Miner", templates.miner, mine(IRON_ORE_ITEM_ID)),
        (
            2,
            "Crystal Miner",
            templates.miner,
            mine(CRYSTAL_ORE_ITEM_ID),
        ),
        (
            2,
            "Harvester",
            templates.harvester,
            harvest(HYDROGEN_ITEM_ID),
        ),
        (
            1,
            "Builder",
            templates.builder,
            ShipBehaviorSaveData::AutoConstruct,
        ),
    ];
    let ships: Vec<_> = ships
        .into_iter()
        .flat_map(|(amount, name, template, behavior)| {
            (1..=amount).map(move |i| (format!("{name} {i}"), template, behavior))
        })
        .collect();

    // All of them start in a circle around the generator
    let mut result = ShipBuilder::default();
    let angle_between_ships = std::f32::consts::TAU / ships.len() as f32;
    for (i, (name, template, behavior)) in ships.into_iter().enumerate() {
        let angle = angle_between_ships * i as f32;
        let position = PolarCoordinates::new(60.0, angle.to_degrees());
        let position = LocalHexPosition::from_polar(home, position);
        // Without any rotation, ships are facing upwards
        let rotation = angle - std::f32::consts::FRAC_PI_2;
        result.add(template, position, rotation, name, behavior, owner);
    }
    result.build()
}
