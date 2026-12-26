//! How ships are ordered, and what they do as soon as they leave the shipyard.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::ShipOrderChange::{MoveForward, Remove};
use common::commands::{ChangeShipOrdersCommand, ShipOrderChange};
use common::components::Ship;
use common::components::shipyard::Shipyard;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID as BUILDER, MOCK_HARVESTING_SHIP_CONFIG_ID as HARVESTER,
    MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_order::ShipOrderId;
use common::types::ship_role::ShipRole;
use game_data::{
    CRYSTAL_ORE_ITEM_ID as CRYSTAL, HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID as IRON, ItemId,
    MOCK_SHIPYARD_MODULE_ID, REFINED_METALS_ITEM_ID as METALS, SILICA_ITEM_ID as SILICA,
    WAFER_ITEM_ID as WAFERS,
};
use helpers::*;
use hexx::Hex;
use persistence::data::{CelestialKindSaveData, InventorySaveData};
use rstest::rstest;
use std::num::NonZeroU32;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::SectorAsteroidBuilder;

/// There's nobody else around, so nobody is going to deliver anything.
fn create_shipyard(modules: u32, metals: u32, wafers: u32) -> (App, Entity) {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe
        .stations
        .add(left(0.0, 0.0), "Shipyard", PersistentFactionId::next())
        .with_basic_modules()
        .with_shipyard(modules, MOCK_SHIPYARD_MODULE_ID)
        .inventory = Some(InventorySaveData {
        items: vec![(METALS, metals), (WAFERS, wafers)],
    });

    let mut app = universe.build();
    let shipyard = find_by_name(&mut app, "Shipyard");
    (app, shipyard)
}

fn order(ship_config: ShipConfigId, amount: u32) -> ShipOrderChange {
    ShipOrderChange::Add {
        ship_config,
        amount: NonZeroU32::new(amount).unwrap(),
    }
}

fn change(app: &mut App, shipyard: Entity, changes: &[ShipOrderChange]) {
    for change in changes {
        app.world_mut().write_message(ChangeShipOrdersCommand {
            station: shipyard.into(),
            change: *change,
        });
    }
    run_ticks(app, 1);
}

fn deliver(app: &mut App, shipyard: Entity, item: ItemId, amount: u32) {
    give(app, shipyard, item, amount);
    app.world_mut()
        .write_message(InventoryForProductionChangedEvent::new(shipyard));
    run_ticks(app, 1);
}

fn in_progress(app: &App, shipyard: Entity) -> Vec<ShipConfigId> {
    let modules = get::<Shipyard>(app, shipyard).modules.values();
    let ships = modules.flat_map(|x| &x.active);
    ships.map(|x| x.ship_config).collect()
}

fn queue(app: &App, shipyard: Entity) -> Vec<(ShipConfigId, u32)> {
    let queue = get::<Shipyard>(app, shipyard).queue.iter();
    queue.map(|x| (x.ship_config, x.amount.get())).collect()
}

/// The id of the order that's currently at the given position.
fn id(app: &App, shipyard: Entity, index: usize) -> ShipOrderId {
    get::<Shipyard>(app, shipyard).queue[index].id
}

#[test]
fn orders_are_built_as_soon_as_there_is_a_free_module() {
    let (mut app, shipyard) = create_shipyard(2, 1000, 1000);
    change(&mut app, shipyard, &[order(MINER, 4), order(BUILDER, 1)]);
    assert_eq!(vec![MINER; 2], in_progress(&app, shipyard));
    assert_eq!(vec![(MINER, 2), (BUILDER, 1)], queue(&app, shipyard));

    run_until(&mut app, 100, "the first ships to be built", |app| {
        count::<IsShip>(app) == 2
    });
    assert_eq!(vec![MINER; 2], in_progress(&app, shipyard));
    assert_eq!(vec![(BUILDER, 1)], queue(&app, shipyard));

    run_until(&mut app, 200, "all ships to be built", |app| {
        count::<IsShip>(app) == 5
    });
    assert!(in_progress(&app, shipyard).is_empty());
    assert!(queue(&app, shipyard).is_empty());
}

#[rstest]
#[case::transporter(TRANSPORTER, [50, 74, 0])]
#[case::miner(MINER, [60, 74, 0])]
#[case::builder(BUILDER, [60, 74, 0])]
#[case::harvester(HARVESTER, [50, 74, 10])]
fn ships_use_up_the_materials_for_their_hull_and_equipment(
    #[case] config: ShipConfigId,
    #[case] expected: [u32; 3],
) {
    let (mut app, shipyard) = create_shipyard(1, 100, 100);
    give(&mut app, shipyard, SILICA, 100);
    change(&mut app, shipyard, &[order(config, 1)]);

    assert_eq!(vec![config], in_progress(&app, shipyard));
    let used = [METALS, WAFERS, SILICA].map(|x| 100 - stored(&app, shipyard, x));
    assert_eq!(expected, used);
}

/// Otherwise, cheap ships would always overtake expensive ones.
#[test]
fn scarce_materials_are_kept_for_the_first_order() {
    let (mut app, shipyard) = create_shipyard(1, 50, 1000);
    change(
        &mut app,
        shipyard,
        &[order(MINER, 1), order(TRANSPORTER, 1)],
    );
    assert!(in_progress(&app, shipyard).is_empty());

    deliver(&mut app, shipyard, METALS, 9);
    assert!(in_progress(&app, shipyard).is_empty());

    deliver(&mut app, shipyard, METALS, 1);
    assert_eq!(vec![MINER], in_progress(&app, shipyard));
    assert_eq!(vec![(TRANSPORTER, 1)], queue(&app, shipyard));
}

/// Harvesters are the only ones that need silica, which isn't there yet.
#[test]
fn other_orders_may_use_whatever_is_left() {
    let (mut app, shipyard) = create_shipyard(1, 99, 1000);
    let orders = [order(HARVESTER, 5), order(TRANSPORTER, 1)];
    change(&mut app, shipyard, &orders);
    assert!(in_progress(&app, shipyard).is_empty());

    // Only the next harvester keeps its materials, not all five of them
    deliver(&mut app, shipyard, METALS, 1);
    assert_eq!(vec![TRANSPORTER], in_progress(&app, shipyard));
    assert_eq!(vec![(HARVESTER, 5)], queue(&app, shipyard));
}

#[rstest]
#[case::by_removing_it(|harvester, _| Remove(harvester), vec![])]
#[case::by_moving_another_one(|_, transporter| MoveForward(transporter), vec![(HARVESTER, 1)])]
fn players_decide_who_gets_the_materials(
    #[case] create_change: fn(ShipOrderId, ShipOrderId) -> ShipOrderChange,
    #[case] expected_queue: Vec<(ShipConfigId, u32)>,
) {
    let (mut app, shipyard) = create_shipyard(1, 50, 1000);
    let orders = [order(HARVESTER, 1), order(TRANSPORTER, 1)];
    change(&mut app, shipyard, &orders);
    assert!(in_progress(&app, shipyard).is_empty());

    let ids = [0, 1].map(|x| id(&app, shipyard, x));
    change(&mut app, shipyard, &[create_change(ids[0], ids[1])]);
    assert_eq!(vec![TRANSPORTER], in_progress(&app, shipyard));
    assert_eq!(expected_queue, queue(&app, shipyard));
}

/// Players click on whatever they saw a moment ago.
#[test]
fn changes_that_arrive_too_late_do_not_affect_other_orders() {
    let (mut app, shipyard) = create_shipyard(1, 60, 1000);
    change(&mut app, shipyard, &[order(HARVESTER, 1), order(MINER, 2)]);
    let [harvester, miners] = [0, 1].map(|x| id(&app, shipyard, x));

    // Clicking twice doesn't remove anything else
    let changes = [Remove(harvester), Remove(harvester), MoveForward(harvester)];
    change(&mut app, shipyard, &changes);
    assert_eq!(vec![MINER], in_progress(&app, shipyard));
    assert_eq!(vec![(MINER, 1)], queue(&app, shipyard));

    // The first one is already under construction, so there's just one left to remove
    change(&mut app, shipyard, &[Remove(miners), order(MINER, 1)]);
    assert_eq!(vec![MINER], in_progress(&app, shipyard));
    assert_eq!(vec![(MINER, 1)], queue(&app, shipyard));
    assert_ne!(miners, id(&app, shipyard, 0));
}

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

    universe
        .stations
        .add(left(0.0, 0.0), "Shipyard", PersistentFactionId::next())
        .with_basic_modules()
        .with_shipyard(1, MOCK_SHIPYARD_MODULE_ID)
        .with_ship_order(config, 1)
        .inventory = Some(InventorySaveData {
        items: vec![(METALS, 100), (WAFERS, 100), (SILICA, 100)],
    });

    let mut app = universe.build();
    run_until(&mut app, 100, "the ship to be built", |app| {
        count::<IsShip>(app) > 0
    });
    let ship = single::<Ship>(&mut app);
    (app, ship)
}

#[rstest]
#[case::transporter(TRANSPORTER, ShipRole::Trade)]
#[case::builder(BUILDER, ShipRole::Construct)]
#[case::miner(MINER, ShipRole::MineAsteroids { ore: IRON })]
#[case::harvester(HARVESTER, ShipRole::HarvestGas { gas: HYDROGEN })]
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
#[case::miner(MINER)]
#[case::harvester(HARVESTER)]
fn new_ships_start_working_right_away(#[case] config: ShipConfigId) {
    let (mut app, ship) = build_ship(config, &[(RIGHT_SECTOR, IRON, HYDROGEN)]);
    run_ticks(&mut app, 1);
    assert!(!is_idle(&app, ship));
}

/// Nobody becomes a trader just because there aren't any asteroids.
#[rstest]
#[case::miner(MINER)]
#[case::harvester(HARVESTER)]
fn new_ships_wait_if_there_is_nothing_to_do(#[case] config: ShipConfigId) {
    let (app, ship) = build_ship(config, &[]);
    assert_eq!(ShipRole::HoldPosition, role_of(&app, ship));
}
