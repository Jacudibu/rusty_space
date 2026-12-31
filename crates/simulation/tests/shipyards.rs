//! How ships are ordered, and what they do as soon as they leave the shipyard.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::ShipOrderChange::{MoveForward, Remove};
use common::commands::{ChangeShipOrdersCommand, ShipOrderChange};
use common::components::shipyard::Shipyard;
use common::components::{Owner, Ship};
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID as BUILDER, MOCK_HARVESTING_SHIP_CONFIG_ID as HARVESTER,
    MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER, ShipDesign,
    ShipTemplateChange,
};
use common::session_data::{ShipConfigId, ShipConfigurationManifest, ShipTemplate, ShipTemplateId};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::ship_order::ShipOrderId;
use common::types::ship_role::{DefaultShipRole, ShipRole};
use economy::{BuyOrders, Inventory};
use game_data::{
    AMMUNITION_ITEM_ID, CRYSTAL_ORE_ITEM_ID as CRYSTAL, GAS_COLLECTOR_ID as GAS_COLLECTOR,
    HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID as IRON, ItemId, ORE_MINING_LASER_ID as LASER,
    REFINED_METALS_ITEM_ID as METALS, SHIP_HULL_MINER_ID, SHIPYARD_MODULE_T0_ID,
    SILICA_ITEM_ID as SILICA, ShipModuleId, ShipyardModuleId, WAFER_ITEM_ID as WAFERS,
};
use helpers::*;
use hexx::Hex;
use persistence::data::{CelestialKindSaveData, InventorySaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use rstest::rstest;
use std::num::NonZeroU32;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::SectorAsteroidBuilder;

const SHIPYARD_MODULE_T1_ID: ShipyardModuleId = ShipyardModuleId::from_name("shipyard_module_t1");

/// There's nobody else around, so nobody is going to deliver anything.
fn create_shipyard(modules: u32, metals: u32, wafers: u32) -> (App, Entity) {
    create_shipyard_with(&[(SHIPYARD_MODULE_T0_ID, modules)], metals, wafers)
}

fn create_shipyard_with(
    modules: &[(ShipyardModuleId, u32)],
    metals: u32,
    wafers: u32,
) -> (App, Entity) {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    let shipyard = universe
        .stations
        .add(left(0.0, 0.0), "Shipyard", faction)
        .with_basic_modules();
    for (module, amount) in modules {
        shipyard.with_shipyard(*amount, *module);
    }
    shipyard.inventory = Some(InventorySaveData {
        items: vec![(METALS, metals), (WAFERS, wafers)],
    });

    let mut app = universe.build();
    let shipyard = find_by_name(&mut app, "Shipyard");
    (app, shipyard)
}

/// It doesn't matter which version this is, shipyards always use the latest one.
fn order(ship: ShipConfigId, amount: u32) -> ShipOrderChange {
    ShipOrderChange::Add {
        template: ship.id,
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

fn latest_version(app: &App, template: ShipTemplateId) -> ShipConfigId {
    let templates = app.world().resource::<ShipConfigurationManifest>();
    templates.get_latest(&template).unwrap().id
}

fn queue(app: &App, shipyard: Entity) -> Vec<(ShipConfigId, u32)> {
    let queue = get::<Shipyard>(app, shipyard).queue.iter();
    queue
        .map(|x| (latest_version(app, x.template), x.amount.get()))
        .collect()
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

/// How many ticks it takes to build a single ship.
fn build_time(module: ShipyardModuleId) -> u32 {
    let (mut app, shipyard) = create_shipyard_with(&[(module, 1)], 1000, 1000);
    change(&mut app, shipyard, &[order(MINER, 1)]);
    let mut ticks = 0;
    while count::<IsShip>(&mut app) == 0 {
        run_ticks(&mut app, 1);
        ticks += 1;
        assert!(ticks < 1000);
    }
    ticks
}

#[test]
fn better_modules_build_ships_in_less_time() {
    let [slow, fast] = [SHIPYARD_MODULE_T0_ID, SHIPYARD_MODULE_T1_ID].map(build_time);
    assert!(slow.abs_diff(2 * fast) <= 2, "{slow} {fast}");
}

/// Slow ones are only going to be used if there's nothing else left.
#[test]
fn the_fastest_module_goes_first() {
    let modules = [(SHIPYARD_MODULE_T0_ID, 1), (SHIPYARD_MODULE_T1_ID, 1)];
    let (mut app, shipyard) = create_shipyard_with(&modules, 1000, 1000);
    let active =
        |app: &App| modules.map(|(id, _)| get::<Shipyard>(app, shipyard).modules[&id].active.len());

    change(&mut app, shipyard, &[order(MINER, 1)]);
    assert_eq!([0, 1], active(&app));
    change(&mut app, shipyard, &[order(MINER, 1)]);
    assert_eq!([1, 1], active(&app));
}

#[rstest]
#[case::transporter(TRANSPORTER, [70, 74, 0])]
#[case::miner(MINER, [80, 74, 0])]
#[case::builder(BUILDER, [60, 74, 0])]
#[case::harvester(HARVESTER, [70, 74, 10])]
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
    let (mut app, shipyard) = create_shipyard(1, 70, 1000);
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
    let (mut app, shipyard) = create_shipyard(1, 139, 1000);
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
    let (mut app, shipyard) = create_shipyard(1, 70, 1000);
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
    let (mut app, shipyard) = create_shipyard(1, 80, 1000);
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

fn design(weapons: &[ShipModuleId]) -> ShipDesign {
    ShipDesign {
        name: "Custom Ship".to_string(),
        hull: SHIP_HULL_MINER_ID,
        modules: weapons.iter().copied().map(Some).collect(),
        ammunition: 0,
        icon: Default::default(),
        role: ShipRole::HoldPosition.into(),
    }
}

fn change_template(app: &mut App, shipyard: Entity, change: ShipTemplateChange) {
    let faction = get::<Owner>(app, shipyard).faction_id;
    let command = PlayerCommand::ChangeShipTemplate(change);
    app.world_mut()
        .write_message(IssuedPlayerCommand { faction, command });
    run_ticks(app, 1);
}

fn create_template(app: &mut App, shipyard: Entity, weapons: &[ShipModuleId]) -> ShipConfigId {
    let mut next_ids = app.world().resource::<NextPersistentIds>().clone();
    let id = next_ids.ship_template();
    let change = ShipTemplateChange::Create(design(weapons));
    change_template(app, shipyard, change);
    latest_version(app, id)
}

fn update_template(
    app: &mut App,
    shipyard: Entity,
    template: ShipTemplateId,
    weapons: &[ShipModuleId],
) -> ShipConfigId {
    let design = design(weapons);
    let change = ShipTemplateChange::Update { template, design };
    change_template(app, shipyard, change);
    latest_version(app, template)
}

/// Ships don't change just because somebody came up with something better.
#[test]
fn only_queued_ships_use_the_new_design() {
    let (mut app, shipyard) = create_shipyard(1, 1000, 1000);
    let old = create_template(&mut app, shipyard, &[LASER]);
    change(&mut app, shipyard, &[order(old, 3)]);
    assert_eq!(vec![old], in_progress(&app, shipyard));

    let new = update_template(&mut app, shipyard, old.id, &[LASER, LASER]);
    assert_ne!(old, new);
    assert_eq!(vec![old], in_progress(&app, shipyard));
    assert_eq!(vec![(new, 2)], queue(&app, shipyard));

    // Whatever has already been ordered will still be built
    let delete = ShipTemplateChange::Delete(old.id);
    change_template(&mut app, shipyard, delete);
    run_until(&mut app, 200, "all ships to be built", |app| {
        count::<IsShip>(app) == 3
    });
    let mut ships = app.world_mut().query::<&Ship>();
    let mut designs: Vec<_> = ships.iter(app.world()).map(|x| x.config_id()).collect();
    designs.sort_by_key(|x| x.version);
    assert_eq!(vec![old, new, new], designs);
}

/// They might have been waiting for something that isn't required anymore.
#[test]
fn queued_ships_with_a_new_design_only_need_its_materials() {
    let (mut app, shipyard) = create_shipyard(1, 100, 100);
    let old = create_template(&mut app, shipyard, &[GAS_COLLECTOR]);
    change(&mut app, shipyard, &[order(old, 1)]);
    assert!(in_progress(&app, shipyard).is_empty());

    let new = update_template(&mut app, shipyard, old.id, &[LASER]);
    assert_eq!(vec![new], in_progress(&app, shipyard));
    assert_eq!(100 - 55, stored(&app, shipyard, METALS));
}

#[test]
fn new_ships_have_ammunition_on_board() {
    let (mut app, shipyard) = create_shipyard(1, 1000, 1000);
    let mut next_ids = app.world().resource::<NextPersistentIds>().clone();
    let design = ShipDesign {
        ammunition: 8,
        ..design(&[])
    };
    let change_design = ShipTemplateChange::Create(design);
    change_template(&mut app, shipyard, change_design);
    let ship = latest_version(&app, next_ids.ship_template());

    change(&mut app, shipyard, &[order(ship, 1)]);
    deliver(&mut app, shipyard, AMMUNITION_ITEM_ID, 7);
    assert!(in_progress(&app, shipyard).is_empty());
    deliver(&mut app, shipyard, AMMUNITION_ITEM_ID, 3);
    assert_eq!(vec![ship], in_progress(&app, shipyard));
    assert_eq!(2, stored(&app, shipyard, AMMUNITION_ITEM_ID));

    run_until(&mut app, 100, "the ship to be built", |app| {
        count::<IsShip>(app) == 1
    });
    let ship = single::<Ship>(&mut app);
    assert_eq!(8, stored(&app, ship, AMMUNITION_ITEM_ID));
    assert_eq!(0, get::<Inventory>(&app, ship).surplus(&AMMUNITION_ITEM_ID));
}

/// Everything else would only waste space that's needed for the ships somebody actually wants to have.
#[test]
fn only_materials_of_existing_designs_are_stored() {
    const STEEL: ItemId = ItemId::from_name("steel_beam_item");
    const PEA_SHOOTER: ShipModuleId = ShipModuleId::from_name("pea_shooter");
    let bought_items = |app: &App, shipyard| -> Vec<ItemId> {
        let orders = get::<BuyOrders>(app, shipyard).orders.keys();
        let materials = orders.filter(|x| [METALS, WAFERS, SILICA, STEEL].contains(x));
        let mut result: Vec<_> = materials.copied().collect();
        result.sort();
        result
    };
    let sorted = |items: &[ItemId]| {
        let mut items = items.to_vec();
        items.sort();
        items
    };

    let (mut app, shipyard) = create_shipyard(1, 1000, 1000);
    assert!(bought_items(&app, shipyard).is_empty());
    let template = create_template(&mut app, shipyard, &[GAS_COLLECTOR]);
    let expected = sorted(&[METALS, WAFERS, SILICA]);
    assert_eq!(expected, bought_items(&app, shipyard));

    update_template(&mut app, shipyard, template.id, &[PEA_SHOOTER]);
    let expected = sorted(&[METALS, WAFERS, STEEL]);
    assert_eq!(expected, bought_items(&app, shipyard));

    // Whatever has already been ordered will still be built
    change(&mut app, shipyard, &[order(template, 1)]);
    let delete = ShipTemplateChange::Delete(template.id);
    change_template(&mut app, shipyard, delete);
    assert_eq!(expected, bought_items(&app, shipyard));

    deliver(&mut app, shipyard, STEEL, 10);
    assert_eq!(1, in_progress(&app, shipyard).len());
    assert!(bought_items(&app, shipyard).is_empty());
}

/// Ships need to pass through the right sector to get there.
const FAR_AWAY: Hex = Hex::new(2, 0);

/// Builds a ship inside the left sector, and waits until it's done.
/// Both the ore and the gas can only be found within the provided sectors, all others are empty.
fn build_ship(config: ShipConfigId, resources: &[(Hex, ItemId, ItemId)]) -> (App, Entity) {
    build_ship_with_role(config, None, resources)
}

/// Same as [build_ship], but whoever has designed it had something else in mind.
fn build_ship_with_role(
    config: ShipConfigId,
    role: Option<DefaultShipRole>,
    resources: &[(Hex, ItemId, ItemId)],
) -> (App, Entity) {
    let mut universe = create_test_app().with_setup(move |app| {
        let mut templates = app.world_mut().resource_mut::<ShipConfigurationManifest>();
        let template = templates.get_template(&config.id).unwrap();
        let mut configuration = template.latest().clone();
        configuration.design.role = role.unwrap_or(configuration.design.role);
        let template = ShipTemplate::new(template.owner, configuration);
        templates.insert(config.id, template);
    });
    let faction = PersistentFactionId::next();
    for (sector, ore, gas) in resources {
        let mut asteroids = SectorAsteroidBuilder::new();
        asteroids.asteroid_materials.push(*ore);
        let gas_giant = CelestialKindSaveData::GasGiant {
            resources: vec![*gas],
        };
        universe
            .sectors
            .add(*sector)
            .with_owner(faction)
            .with_asteroids(asteroids)
            .with_celestial(SectorCelestialBuilder::new(gas_giant, Vec2::Y * 300.0));
    }
    for sector in [LEFT_SECTOR, RIGHT_SECTOR, FAR_AWAY] {
        if resources.iter().all(|x| x.0 != sector) {
            universe.sectors.add(sector).with_owner(faction);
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
        .add(left(0.0, 0.0), "Shipyard", faction)
        .with_basic_modules()
        .with_shipyard(1, SHIPYARD_MODULE_T0_ID)
        .with_ship_order(config.id, 1)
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

/// None of these is what a miner usually does, and there might be something else that's closer.
#[rstest]
#[case::other_ore(ShipRole::MineAsteroids { ore: CRYSTAL }, true)]
#[case::other_job(ShipRole::Trade, true)]
#[case::no_job(ShipRole::HoldPosition, true)]
// The universe might have changed since somebody has designed the ship
#[case::missing_ore(ShipRole::MineAsteroids { ore: SILICA }, false)]
#[case::missing_equipment(ShipRole::Construct, false)]
fn players_decide_what_new_ships_do(#[case] role: ShipRole, #[case] is_possible: bool) {
    let resources = [(RIGHT_SECTOR, IRON, HYDROGEN), (FAR_AWAY, CRYSTAL, CRYSTAL)];
    let (app, ship) = build_ship_with_role(MINER, Some(role.into()), &resources);
    let expected = if is_possible {
        role
    } else {
        ShipRole::HoldPosition
    };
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
