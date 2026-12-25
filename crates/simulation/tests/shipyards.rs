//! What happens to ships as soon as they leave the shipyard.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::components::Ship;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_role::ShipRole;
use game_data::{
    CRYSTAL_ORE_ITEM_ID as CRYSTAL, HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID as IRON, ItemId,
    MOCK_SHIPYARD_MODULE_ID, REFINED_METALS_ITEM_ID, WAFER_ITEM_ID,
};
use helpers::*;
use hexx::Hex;
use persistence::data::{CelestialKindSaveData, InventorySaveData};
use rstest::rstest;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::SectorAsteroidBuilder;

/// Ships need to pass through the right sector to get there.
const FAR_AWAY: Hex = Hex::new(2, 0);

/// Builds a ship inside the left sector, and waits until it's done.
/// Both the ore and the gas can only be found within the provided sectors, all others are empty.
fn build_ship(config: ShipConfigId, resources: &[(Hex, ItemId, ItemId)]) -> (App, Entity) {
    let mut universe = create_test_app();
    for (sector, ore, gas) in resources {
        let mut asteroids = SectorAsteroidBuilder::new();
        asteroids.asteroid_materials.push(*ore);
        let gas_giant = CelestialKindSaveData::GasGiant {
            resources: vec![*gas],
        };
        universe
            .sectors
            .add(*sector)
            .with_asteroids(asteroids)
            .with_celestial(SectorCelestialBuilder::new(gas_giant, Vec2::Y * 300.0));
    }
    for sector in [LEFT_SECTOR, RIGHT_SECTOR, FAR_AWAY] {
        if resources.iter().all(|x| x.0 != sector) {
            universe.sectors.add(sector);
        }
    }
    for (from, to) in [(LEFT_SECTOR, RIGHT_SECTOR), (RIGHT_SECTOR, FAR_AWAY)] {
        universe.gate_pairs.add(
            LocalHexPosition::new(from, Vec2::new(250.0, 0.0)),
            LocalHexPosition::new(to, Vec2::new(-250.0, 0.0)),
        );
    }

    let shipyard = universe
        .stations
        .add(left(0.0, 0.0), "Shipyard", PersistentFactionId::next())
        .with_basic_modules()
        .with_shipyard(1, MOCK_SHIPYARD_MODULE_ID);
    shipyard.shipyard_modules.as_mut().unwrap().queue = vec![config];
    shipyard.inventory = Some(InventorySaveData {
        items: vec![(REFINED_METALS_ITEM_ID, 100), (WAFER_ITEM_ID, 100)],
    });

    let mut app = universe.build();
    run_until(&mut app, 100, "the ship to be built", |app| {
        count::<IsShip>(app) > 0
    });
    let ship = single::<Ship>(&mut app);
    (app, ship)
}

#[rstest]
#[case::transporter(MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipRole::Trade)]
#[case::builder(MOCK_CONSTRUCTION_SHIP_CONFIG_ID, ShipRole::Construct)]
#[case::miner(MOCK_MINING_SHIP_CONFIG_ID, ShipRole::MineAsteroids { ore: IRON })]
#[case::harvester(MOCK_HARVESTING_SHIP_CONFIG_ID, ShipRole::HarvestGas { gas: HYDROGEN })]
fn new_ships_do_what_they_were_built_for(
    #[case] config: ShipConfigId,
    #[case] expected: ShipRole,
    #[values(true, false)] closest_first: bool,
) {
    let mut resources = [(RIGHT_SECTOR, IRON, HYDROGEN), (FAR_AWAY, CRYSTAL, CRYSTAL)];
    if !closest_first {
        resources.reverse();
    }
    let (app, ship) = build_ship(config, &resources);
    assert_eq!(expected, role_of(&app, ship));
}

#[rstest]
#[case::miner(MOCK_MINING_SHIP_CONFIG_ID)]
#[case::harvester(MOCK_HARVESTING_SHIP_CONFIG_ID)]
fn new_ships_start_working_right_away(#[case] config: ShipConfigId) {
    let (mut app, ship) = build_ship(config, &[(RIGHT_SECTOR, IRON, HYDROGEN)]);
    run_ticks(&mut app, 1);
    assert!(!is_idle(&app, ship));
}

/// Nobody becomes a trader just because there aren't any asteroids.
#[rstest]
#[case::miner(MOCK_MINING_SHIP_CONFIG_ID)]
#[case::harvester(MOCK_HARVESTING_SHIP_CONFIG_ID)]
fn new_ships_wait_if_there_is_nothing_to_do(#[case] config: ShipConfigId) {
    let (app, ship) = build_ship(config, &[]);
    assert_eq!(ShipRole::HoldPosition, role_of(&app, ship));
}
