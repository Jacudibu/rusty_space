use crate::settings::Settings;
use crate::test_universe::coordinates::{BOTTOM_LEFT, CENTER, RIGHT};
use common::components::Faction;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::TypedPersistentEntityId;
use common::types::polar_coordinates::PolarCoordinates;
use game_data::{
    ConstructableModuleId, DOCKING_MODULE_T0_ID, REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
    SILICA_RECIPE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID, SOLAR_PANELS_MODULE_T0_ID,
    STORAGE_MODULE_T0_ID, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID,
};
use map_generation::ORBITS;
use persistence::data::StationSaveData;
use universe_builder::station_builder::StationBuilder;

pub fn create_test_data(
    player_faction: TypedPersistentEntityId<Faction>,
    settings: &Settings,
) -> Vec<StationSaveData> {
    let mut result = StationBuilder::default();

    result
        .add(
            LocalHexPosition::from_polar(BOTTOM_LEFT, PolarCoordinates::new(200.0, 220.0)),
            "Forge",
            player_faction,
        )
        .with_storage(settings.storage_modules, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        )
        .with_construction_site(
            vec![
                ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
                ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
            ],
            0.0,
        );

    result
        .add(
            LocalHexPosition::from_polar(CENTER, PolarCoordinates::new(200.0, 90.0)),
            "Crystal Processor",
            player_faction,
        )
        .with_storage(settings.storage_modules, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_production(1, SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID)
        .with_construction_site(
            vec![ConstructableModuleId::ProductionModule(
                SILICA_PRODUCTION_MODULE_T0_ID,
            )],
            0.0,
        );

    result
        .add(
            LocalHexPosition::from_polar(CENTER, PolarCoordinates::new(200.0, 300.0)),
            "Wafer Fab",
            player_faction,
        )
        .with_storage(settings.storage_modules, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_production(3, WAFERS_PRODUCTION_MODULE_T0_ID, WAFERS_RECIPE_T0_ID)
        .with_construction_site(
            vec![
                ConstructableModuleId::ProductionModule(WAFERS_PRODUCTION_MODULE_T0_ID),
                ConstructableModuleId::ProductionModule(WAFERS_PRODUCTION_MODULE_T0_ID),
                ConstructableModuleId::ProductionModule(WAFERS_PRODUCTION_MODULE_T0_ID),
                ConstructableModuleId::ProductionModule(WAFERS_PRODUCTION_MODULE_T0_ID),
            ],
            150.0,
        );

    result
        .add(
            LocalHexPosition::from_polar(CENTER, PolarCoordinates::new(200.0, 160.0)),
            "Shipyard",
            player_faction,
        )
        .with_storage(settings.storage_modules, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_shipyard(2, SHIPYARD_MODULE_T0_ID);

    // More than enough to power all the generators
    result
        .add(
            LocalHexPosition::from_polar(RIGHT, PolarCoordinates::new(ORBITS[0], 320.0)),
            "Solar Farm",
            player_faction,
        )
        .with_storage(settings.storage_modules, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_production(8, SOLAR_PANELS_MODULE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID);

    result.build().data
}
