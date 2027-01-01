//! Some ships leave a wreck behind, and others tug it to a station that takes it apart.

mod helpers;

use bevy::prelude::{App, Entity, With};
use common::commands::{
    DestroyShipCommand, DestroyStationCommand, TaskInsertionMode, TearDownModuleCommand,
};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::{
    Engine, InSector, Owner, PulledBy, Rotation, Ship, Station, TuggedBy, Tugging, Wreck,
};
use common::constants;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipConfigurationManifest,
};
use common::types::entity_id_map::WreckIdMap;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
use common::types::sector_position::SectorPosition;
use common::types::ship_role::ShipRole;
use common::types::ship_tasks::{RecycleWreck, TransferItems};
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY, IRON_ORE_ITEM_ID as IRON, ItemId,
    RECYCLING_MODULE_T1_ID, RecyclingModuleId, RecyclingModuleManifest, ShipSize,
};
use helpers::*;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use rstest::rstest;
use ship_ai::ChangeRoleCommand;
use std::collections::BTreeMap;
use test_utils::test_app::{TUG_SHIP_CONFIG_ID, TestApp, WRECK_PARTS};

const HOLD: ShipBehaviorSaveData = ShipBehaviorSaveData::HoldPosition;
const RECYCLE: ShipBehaviorSaveData = ShipBehaviorSaveData::AutoRecycle { station: None };
const WRECK_OF: ShipConfigId = MOCK_MINING_SHIP_CONFIG_ID;

/// Two connected sectors, both of them are ours.
struct Setup {
    universe: TestApp,
    us: PersistentFactionId,
}

impl Setup {
    fn new() -> Self {
        let mut universe = create_test_app();
        let us = PersistentFactionId::next();
        for sector in [LEFT_SECTOR, RIGHT_SECTOR] {
            let sector = universe.sectors.add(sector);
            sector.with_owner(us).with_energy_cells(1_000);
        }
        let gates = &mut universe.gate_pairs;
        gates.add(left(200.0, 0.0), right(-200.0, 0.0));
        Self { universe, us }
    }

    fn add_station(
        &mut self,
        position: common::types::local_hex_position::LocalHexPosition,
        name: &str,
        energy_cells: u32,
    ) -> PersistentStationId {
        let station = self.universe.stations.add(position, name, self.us);
        station.with_basic_modules();
        station.with_recycling(1, RECYCLING_MODULE_T1_ID);
        station.inventory = Some(InventorySaveData {
            items: vec![(ENERGY, energy_cells)],
        });
        station.id
    }

    fn add_ship(&mut self, config: ShipConfigId, x: f32, name: &str, role: ShipBehaviorSaveData) {
        let ships = &mut self.universe.ships;
        ships.add(config, left(x, 0.0), 0.0, name, role, self.us);
    }

    fn add_wreck(&mut self, x: f32, iron: u32) {
        let position = left(x, 0.0);
        self.universe
            .add_wreck(WRECK_OF, position, vec![(IRON, iron)]);
    }
}

/// A wreck in between our tug and our station.
fn create_app(role: ShipBehaviorSaveData, energy_cells: u32) -> App {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", energy_cells);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -100.0, "Tug", role);
    setup.add_wreck(0.0, 5);
    setup.universe.build()
}

fn find(app: &mut App) -> [Entity; 3] {
    let [tug, station] = ["Tug", "Station"].map(|x| find_by_name(app, x));
    [tug, station, single::<Wreck>(app)]
}

fn recycle(app: &mut App, ship: Entity, wreck: Entity, station: Entity) {
    let task = RecycleWreck::new(wreck.into(), station.into());
    command(app, ship, task, TaskInsertionMode::Append);
}

fn is_tugging(app: &App, ship: Entity) -> bool {
    app.world().get::<Tugging>(ship).is_some()
}

fn pulled_by(app: &App, wreck: Entity) -> Option<Entity> {
    let pulled_by = app.world().get::<PulledBy>(wreck);
    pulled_by.map(|x| x.station.into())
}

fn wrecks(app: &mut App) -> usize {
    count::<With<Wreck>>(app)
}

/// Everything that should come out of the wreck, including its cargo.
fn expected_items(iron: u32) -> BTreeMap<ItemId, u32> {
    let mut items = BTreeMap::from(WRECK_PARTS);
    items.insert(IRON, iron);
    items
}

fn attached_wrecks(app: &mut App, station: Entity) -> Vec<(Entity, PulledBy)> {
    let world = app.world_mut();
    let mut wrecks = world.query::<(Entity, &PulledBy)>();
    let wrecks = wrecks.iter(world).filter(|(_, x)| x.station == station);
    wrecks.map(|(entity, x)| (entity, x.clone())).collect()
}

/// None of the modules has a wreck.
fn is_done(app: &mut App, station: Entity) -> bool {
    attached_wrecks(app, station).is_empty()
}

fn is_recycling(app: &mut App, station: Entity) -> bool {
    let wrecks = attached_wrecks(app, station);
    wrecks.iter().any(|(_, x)| x.step.is_some())
}

/// Everything that hasn't been recovered yet.
fn remaining_items(app: &App, wreck: Entity) -> u32 {
    let parts: u32 = get::<Wreck>(app, wreck).parts().values().sum();
    parts + stored(app, wreck, IRON)
}

fn weight_of(app: &App, config: ShipConfigId) -> f32 {
    let templates = app.world().resource::<ShipConfigurationManifest>();
    let stats = &templates.get_by_id(&config).unwrap().computed_stats;
    stats.weight as f32
}

#[rstest]
#[case::light(TUG_SHIP_CONFIG_ID)]
#[case::heavy(MOCK_TRANSPORT_SHIP_CONFIG_ID)]
fn wrecks_slow_ships_down_by_their_weight(#[case] wreck_of: ShipConfigId) {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -200.0, "Tug", HOLD);
    let position = left(-100.0, 0.0);
    setup.universe.add_wreck(wreck_of, position, Vec::new());
    let mut app = setup.universe.build();
    let [tug, station, wreck] = find(&mut app);
    let engine = get::<Engine>(&app, tug).clone();
    recycle(&mut app, tug, wreck, station);

    let start = position_of(&app, wreck);
    run_until(&mut app, 500, "the wreck to be attached", |app| {
        is_tugging(app, tug)
    });
    assert!(distance(&app, wreck, start) <= constants::PULL_OF_TRACTOR_BEAM);
    assert!(distance(&app, tug, start) <= constants::TRACTOR_BEAM_RANGE);

    // Both of them are small ones
    let distance_to_wreck = 2.0 * ShipSize::S.radius();
    run_ticks(&mut app, 10);
    let mut fastest = 0.0_f32;
    let mut ticks = 0;
    loop {
        app.update();
        ticks += 1;
        assert!(ticks < 1_000, "This takes too long");
        if !is_tugging(&app, tug) {
            break;
        }
        fastest = fastest.max(get::<ShipVelocity>(&app, tug).forward);
        let position = position_of(&app, tug).local_position;
        let behind = position - get::<Rotation>(&app, tug).forward() * distance_to_wreck;
        let actual = position_of(&app, wreck).local_position;
        assert!(actual.distance(behind) < 0.1, "{actual} {behind}");
    }
    let [weight, additional_weight] = [TUG_SHIP_CONFIG_ID, wreck_of].map(|x| weight_of(&app, x));
    let limit = engine.max_speed * (weight / (weight + additional_weight)).sqrt();
    assert!(
        (limit * 0.5..=limit + 0.001).contains(&fastest),
        "{fastest} {limit}"
    );

    // The station takes care of the rest
    assert!(is_idle(&app, tug));
    let position_of_station = position_of(&app, station);
    let distance_to_station = distance(&app, wreck, position_of_station);
    assert!(
        distance_to_station <= constants::TRACTOR_BEAM_RANGE_OF_STATIONS,
        "{distance_to_station}"
    );
    assert!(distance_to_station > constants::DISTANCE_TO_RECYCLED_WRECKS);
    app.update();
    assert_eq!(Some(station), pulled_by(&app, wreck));
    assert_eq!(engine, *get::<Engine>(&app, tug));
    run_until(&mut app, 50, "the wreck to arrive", |app| {
        is_recycling(app, station)
    });
    let distance_to_station = distance(&app, wreck, position_of_station);
    assert!((distance_to_station - constants::DISTANCE_TO_RECYCLED_WRECKS).abs() < 1.0);
    run_until(&mut app, 1_000, "the wreck to be taken apart", |app| {
        app.world().get_entity(wreck).is_err()
    });
    let ids = app.world().resource::<WreckIdMap>();
    assert!(ids.get_id(&wreck.into()).is_none());
    assert!(is_done(&mut app, station));
}

#[rstest]
#[case::right_at_the_border(1.0, true)]
#[case::a_bit_too_far(-1.0, false)]
fn stations_pull_in_wrecks_without_any_ships(#[case] offset: f32, #[case] is_in_range: bool) {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    let x = 150.0 - constants::TRACTOR_BEAM_RANGE_OF_STATIONS + offset;
    setup.add_wreck(x, 5);
    let mut app = setup.universe.build();
    let station = find_by_name(&mut app, "Station");
    let wreck = single::<Wreck>(&mut app);
    let start = position_of(&app, wreck);
    run_ticks(&mut app, 20);
    let way = distance(&app, wreck, start);
    if !is_in_range {
        assert_eq!((0.0, None), (way, pulled_by(&app, wreck)));
        return;
    }
    assert!((1.0..=20.0 * constants::PULL_OF_TRACTOR_BEAM).contains(&way));
    assert!(!is_recycling(&mut app, station));
    run_until(&mut app, 50, "the wreck to arrive", |app| {
        is_recycling(app, station)
    });
    let total: u32 = expected_items(5).values().sum();
    assert_eq!(total, remaining_items(&app, wreck));
}

#[test]
fn the_closest_station_pulls_in_the_wreck() {
    let mut setup = Setup::new();
    setup.add_station(left(-60.0, 0.0), "Far", 1_000);
    setup.add_station(left(50.0, 0.0), "Close", 1_000);
    setup.add_wreck(0.0, 0);
    let mut app = setup.universe.build();
    let wreck = single::<Wreck>(&mut app);
    app.update();
    let close = find_by_name(&mut app, "Close");
    assert_eq!(Some(close), pulled_by(&app, wreck));
}

/// All the others have to wait outside.
#[test]
fn every_module_only_has_a_single_beam() {
    let mut setup = Setup::new();
    let stations = &mut setup.universe.stations;
    let station = stations.add(left(0.0, 0.0), "Station", setup.us);
    station.with_basic_modules();
    station.with_recycling(1, RECYCLING_MODULE_T1_ID);
    station.with_recycling(1, RecyclingModuleId::from_name("recycling_module_t2"));
    station.inventory = Some(InventorySaveData {
        items: vec![(ENERGY, 1_000)],
    });
    for x in [90.0, 50.0, 80.0, 60.0, 70.0] {
        setup.add_wreck(x, 0);
    }
    let mut app = setup.universe.build();
    let station = find_by_name(&mut app, "Station");
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &SectorPosition), With<Wreck>>();
    let wrecks = query.iter(world).map(|(x, y)| (x, y.local_position.x));
    let mut by_distance: Vec<_> = wrecks.collect();
    by_distance.sort_by(|a, b| a.1.total_cmp(&b.1));
    let by_distance: Vec<_> = by_distance.into_iter().map(|(x, _)| x).collect();

    let mut order = Vec::new();
    let mut ticks = 0;
    while count::<With<Wreck>>(&mut app) > 0 {
        app.update();
        ticks += 1;
        assert!(ticks < 5_000, "This takes too long");
        let attached = attached_wrecks(&mut app, station);
        assert!(attached.len() <= 2);
        if let [(_, a), (_, b)] = &attached[..] {
            assert_ne!(a.module, b.module);
        }
        let mut new: Vec<_> = attached.into_iter().map(|(x, _)| x).collect();
        new.retain(|x| !order.contains(x));
        new.sort_by_key(|x| by_distance.iter().position(|y| x == y));
        order.extend(new);
        for wreck in &by_distance {
            let is_waiting = !order.contains(wreck);
            if is_waiting {
                assert!(distance(&app, *wreck, position_of(&app, station)) >= 60.0);
            }
        }
    }
    assert_eq!(by_distance, order);
}

#[rstest]
#[case::destroyed(|app: &mut App, station: Entity| {
    let station = station.into();
    app.world_mut().write_message(DestroyStationCommand { station });
})]
#[case::without_a_module(|app: &mut App, station: Entity| {
    app.world_mut().write_message(TearDownModuleCommand {
        station: station.into(),
        module: ConstructableModuleId::RecyclingModule(RECYCLING_MODULE_T1_ID),
    });
})]
#[case::without_power(|app: &mut App, station: Entity| {
    let sector = sector_of(app, station);
    app.world_mut().entity_mut(sector).remove::<Owner>();
})]
fn wrecks_stop_if_the_station_is_unable_to_pull_them(#[case] change: fn(&mut App, Entity)) {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_wreck(60.0, 0);
    let mut app = setup.universe.build();
    let station = find_by_name(&mut app, "Station");
    let wreck = single::<Wreck>(&mut app);
    run_ticks(&mut app, 5);
    assert_eq!(Some(station), pulled_by(&app, wreck));
    change(&mut app, station);
    run_ticks(&mut app, 3);
    assert_eq!(None, pulled_by(&app, wreck));
    let position = position_of(&app, wreck);
    run_ticks(&mut app, 50);
    assert_eq!(position, position_of(&app, wreck));
}

#[test]
fn ships_keep_their_hands_off_wrecks_that_are_pulled_by_a_station() {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, 50.0, "Tug", HOLD);
    setup.add_ship(TUG_SHIP_CONFIG_ID, 40.0, "Recycler", RECYCLE);
    setup.add_wreck(60.0, 0);
    let mut app = setup.universe.build();
    let [tug, station, wreck] = find(&mut app);
    // Even if it's right there already, and the station is the one that's faster
    recycle(&mut app, tug, wreck, station);
    run_until(&mut app, 1_000, "the wreck to be taken apart", |app| {
        assert!(app.world().get::<TuggedBy>(wreck).is_none());
        app.world().get_entity(wreck).is_err()
    });
    app.update();
    let recycler = find_by_name(&mut app, "Recycler");
    assert!(is_idle(&app, tug) && is_idle(&app, recycler));
}

#[test]
fn recycling_takes_energy_and_returns_the_parts() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, wreck] = find(&mut app);
    let expected = expected_items(5);
    let energy = stored(&app, station, ENERGY);

    run_until(&mut app, 2_000, "the delivery", |app| {
        is_recycling(app, station)
    });
    let total: u32 = expected.values().sum();
    assert_eq!(total, remaining_items(&app, wreck));
    for item in expected.keys() {
        assert_eq!(0, stored(&app, station, *item));
    }

    // Nothing disappears in between
    for _ in 0..150 {
        app.update();
        if app.world().get_entity(wreck).is_err() {
            break;
        }
        let in_storage: u32 = expected.keys().map(|x| stored(&app, station, *x)).sum();
        assert_eq!(total, remaining_items(&app, wreck) + in_storage);
    }
    run_until(&mut app, 2_000, "the wreck to be taken apart", |app| {
        is_done(app, station)
    });
    for (item, amount) in &expected {
        assert_eq!(*amount, stored(&app, station, *item), "{item:?}");
        // There's no other use for them, so they need to be sold
        let sells = get::<SellOrders>(&app, station);
        assert!(sells.orders()[item].amount > 0, "{item:?}");
    }
    let modules = app.world().resource::<RecyclingModuleManifest>();
    let module = &modules[RECYCLING_MODULE_T1_ID];
    let energy = energy - stored(&app, station, ENERGY);
    assert_eq!(total.div_ceil(module.items) * module.energy_cells, energy);
    let buys = get::<BuyOrders>(&app, station);
    assert!(buys.orders().contains_key(&ENERGY));
}

#[test]
fn nothing_gets_recycled_without_energy() {
    let mut app = create_app(RECYCLE, 0);
    let [_, station, wreck] = find(&mut app);
    run_until(&mut app, 2_000, "the delivery", |app| {
        pulled_by(app, wreck).is_some()
    });
    run_ticks(&mut app, 300);
    assert!(!is_recycling(&mut app, station));
    assert_eq!(Some(station), pulled_by(&app, wreck));

    give(&mut app, station, ENERGY, 500);
    run_until(&mut app, 2_000, "the wreck to be taken apart", |app| {
        is_done(app, station)
    });
}

#[test]
fn items_wait_until_there_is_enough_space() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, wreck] = find(&mut app);
    let expected = expected_items(5);
    run_until(&mut app, 2_000, "the delivery", |app| {
        is_recycling(app, station)
    });
    let capacity = get::<Inventory>(&app, station).capacity();
    let set_capacity = |app: &mut App, capacity| {
        let mut inventory = app.world_mut().get_mut::<Inventory>(station).unwrap();
        inventory.set_capacity(capacity);
    };
    let energy = stored(&app, station, ENERGY);
    set_capacity(&mut app, 0);
    run_ticks(&mut app, 500);
    let total: u32 = expected.values().sum();
    assert_eq!(total, remaining_items(&app, wreck));
    assert!(is_recycling(&mut app, station));
    assert_eq!(energy, stored(&app, station, ENERGY));

    set_capacity(&mut app, capacity);
    run_until(&mut app, 2_000, "the wreck to be taken apart", |app| {
        is_done(app, station)
    });
    for (item, amount) in expected {
        assert_eq!(amount, stored(&app, station, item));
    }
}

/// Everything that hasn't been recovered yet is still there for somebody else.
#[test]
fn torn_down_modules_leave_the_rest_of_the_wreck() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, wreck] = find(&mut app);
    run_until(&mut app, 2_000, "the delivery", |app| {
        is_recycling(app, station)
    });
    let total = remaining_items(&app, wreck);
    run_until(&mut app, 200, "the first items", |app| {
        remaining_items(app, wreck) < total
    });
    let left = remaining_items(&app, wreck);
    let energy = stored(&app, station, ENERGY);

    app.world_mut().write_message(TearDownModuleCommand {
        station: station.into(),
        module: ConstructableModuleId::RecyclingModule(RECYCLING_MODULE_T1_ID),
    });
    run_ticks(&mut app, 50);
    assert_eq!(None, pulled_by(&app, wreck));
    assert_eq!(left, remaining_items(&app, wreck));
    let modules = app.world().resource::<RecyclingModuleManifest>();
    let used = modules[RECYCLING_MODULE_T1_ID].energy_cells;
    assert_eq!(energy + used, stored(&app, station, ENERGY));
}

/// It doesn't need to wait for them. Nobody else gets what they are going to pick up.
#[test]
fn modules_leave_the_cargo_that_was_promised_to_a_ship() {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_ship(MOCK_TRANSPORT_SHIP_CONFIG_ID, -300.0, "Ship", HOLD);
    setup.add_wreck(100.0, 5);
    let mut app = setup.universe.build();
    let [ship, station] = ["Ship", "Station"].map(|x| find_by_name(&mut app, x));
    let wreck = single::<Wreck>(&mut app);
    let mut engine = get::<Engine>(&app, ship).clone();
    engine.max_speed = 1.0;
    app.world_mut().entity_mut(ship).insert(engine);
    let target = TypedEntity::Wreck(wreck.into());
    let task = TaskKind::from(TransferItems::new(target, ExchangeWareData::Buy(IRON, 5)));
    command(&mut app, ship, task, TaskInsertionMode::Append);
    run_until(&mut app, 1_000, "all parts", |app| {
        get::<Wreck>(app, wreck).parts().is_empty()
    });
    run_ticks(&mut app, 2);
    assert!(is_done(&mut app, station));
    assert_eq!([5, 0], [wreck, station].map(|x| stored(&app, x, IRON)));

    // There's nothing left once it's gone
    let position = position_of(&app, wreck);
    app.world_mut().entity_mut(ship).insert(position);
    run_until(&mut app, 500, "the rest to disappear", |app| {
        app.world().get_entity(wreck).is_err()
    });
    assert_eq!([5, 0], [ship, station].map(|x| stored(&app, x, IRON)));
}

#[test]
fn wrecks_stay_where_they_are_if_the_ship_has_to_do_something_else() {
    let mut app = create_app(HOLD, 1_000);
    let [tug, station, wreck] = find(&mut app);
    recycle(&mut app, tug, wreck, station);
    run_until(&mut app, 500, "the wreck to be attached", |app| {
        is_tugging(app, tug)
    });
    run_ticks(&mut app, 25);
    app.world_mut().write_message(ChangeRoleCommand {
        entity: tug.into(),
        role: ShipRole::HoldPosition,
        cancel_tasks: true,
    });
    run_ticks(&mut app, 2);
    assert!(!is_tugging(&app, tug));
    let position = position_of(&app, wreck);
    run_ticks(&mut app, 50);
    assert_eq!(position, position_of(&app, wreck));
    assert!(position.local_position.x > 0.0);

    // It still works the next time
    recycle(&mut app, tug, wreck, station);
    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
}

#[test]
fn nobody_steals_a_wreck_that_is_already_attached() {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -100.0, "Tug", HOLD);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -120.0, "Other Tug", HOLD);
    setup.add_ship(MOCK_TRANSPORT_SHIP_CONFIG_ID, -140.0, "Transporter", HOLD);
    setup.add_wreck(0.0, 5);
    let mut app = setup.universe.build();
    let [tug, station, wreck] = find(&mut app);
    let [other, transporter] = ["Other Tug", "Transporter"].map(|x| find_by_name(&mut app, x));
    // There's no tractor beam
    recycle(&mut app, transporter, wreck, station);
    app.update();
    assert!(is_idle(&app, transporter));

    // Both of them try at first
    for ship in [tug, other] {
        recycle(&mut app, ship, wreck, station);
    }
    run_until(&mut app, 500, "the wreck to be attached", |app| {
        app.world().get::<TuggedBy>(wreck).is_some()
    });
    let winner = get::<TuggedBy>(&app, wreck).ship();
    run_until(&mut app, 100, "the other one to give up", |app| {
        is_idle(app, tug) || is_idle(app, other)
    });
    assert_eq!(winner, get::<TuggedBy>(&app, wreck).ship());
    let loser = if winner == tug { other } else { tug };
    recycle(&mut app, loser, wreck, station);
    app.update();
    assert!(is_idle(&app, loser));
    assert!(!is_idle(&app, winner.into()));
}

#[test]
fn recyclers_choose_the_station_closest_to_the_wreck() {
    let mut setup = Setup::new();
    // The first one is closer to the ship
    setup.add_station(left(-300.0, 0.0), "Far", 1_000);
    setup.add_station(left(200.0, 200.0), "Close", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -200.0, "Tug", RECYCLE);
    setup.add_wreck(150.0, 0);
    let mut app = setup.universe.build();
    let [far, close] = ["Far", "Close"].map(|x| find_by_name(&mut app, x));
    run_until(&mut app, 2_000, "the delivery", |app| !is_done(app, close));
    assert!(is_done(&mut app, far));
}

#[test]
fn recyclers_only_work_for_their_own_station() {
    let mut setup = Setup::new();
    let assigned = setup.add_station(left(-300.0, 0.0), "Far", 1_000);
    setup.add_station(left(200.0, 200.0), "Close", 1_000);
    let role = ShipBehaviorSaveData::AutoRecycle {
        station: Some(assigned),
    };
    setup.add_ship(TUG_SHIP_CONFIG_ID, -200.0, "Tug", role);
    setup.add_wreck(-100.0, 0);
    setup.add_wreck(150.0, 0);
    let mut app = setup.universe.build();
    let [far, close, tug] = ["Far", "Close", "Tug"].map(|x| find_by_name(&mut app, x));
    run_until(&mut app, 2_000, "the first delivery", |app| {
        !is_done(app, far)
    });
    assert!(is_done(&mut app, close));
    // The remaining one is next, even though it's far away
    run_until(&mut app, 500, "the next task", |app| !is_idle(app, tug));

    app.world_mut().write_message(DestroyStationCommand {
        station: far.into(),
    });
    run_until(&mut app, 500, "the ship to notice that", |app| {
        is_idle(app, tug) && role_of(app, tug) == ShipRole::HoldPosition
    });
    // That's including whatever is left of the first one
    assert_eq!(2, wrecks(&mut app));
}

/// They would haul them back and forth between both stations if they didn't.
#[test]
fn recyclers_ignore_wrecks_that_only_have_to_wait() {
    let mut setup = Setup::new();
    // None of them is able to do anything without energy cells
    let assigned = setup.add_station(left(-200.0, 0.0), "Station", 0);
    setup.add_station(left(200.0, 0.0), "Other Station", 0);
    let role = ShipBehaviorSaveData::AutoRecycle {
        station: Some(assigned),
    };
    setup.add_ship(TUG_SHIP_CONFIG_ID, 0.0, "Tug", role);
    setup.add_ship(TUG_SHIP_CONFIG_ID, 20.0, "Other Tug", RECYCLE);
    for x in [-120.0, -130.0, 120.0, 130.0] {
        setup.add_wreck(x, 0);
    }
    let mut app = setup.universe.build();
    let tugs = ["Tug", "Other Tug"].map(|x| find_by_name(&mut app, x));
    for _ in 0..200 {
        app.update();
        assert!(tugs.iter().all(|x| is_idle(&app, *x)));
    }
    assert_eq!(4, wrecks(&mut app));
}

/// It would just be in the way of the first one.
#[test]
fn every_wreck_only_needs_a_single_ship() {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    for i in 0..3 {
        let name = format!("Tug {i}");
        setup.add_ship(TUG_SHIP_CONFIG_ID, -100.0 - 20.0 * i as f32, &name, RECYCLE);
    }
    setup.add_wreck(0.0, 0);
    setup.add_wreck(50.0, 0);
    let mut app = setup.universe.build();
    let tugs = [0, 1, 2].map(|x| find_by_name(&mut app, &format!("Tug {x}")));
    run_ticks(&mut app, 50);
    assert_eq!(1, tugs.iter().filter(|x| is_idle(&app, **x)).count());
}

/// The station is on the other side.
fn create_app_with_gate() -> App {
    let mut setup = Setup::new();
    setup.add_station(right(-100.0, 100.0), "Station", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, 80.0, "Tug", RECYCLE);
    setup.add_wreck(120.0, 5);
    setup.universe.build()
}

fn is_inside_gate(app: &App, ship: Entity) -> bool {
    app.world().get::<InSector<Ship>>(ship).is_none()
}

#[test]
fn wrecks_are_tugged_through_gates() {
    let mut app = create_app_with_gate();
    let [tug, station, wreck] = find(&mut app);
    run_until(&mut app, 1_000, "the ship to enter the gate", |app| {
        is_inside_gate(app, tug)
    });
    app.update();
    assert!(app.world().get::<InSector<Wreck>>(wreck).is_none());
    run_until(&mut app, 1_000, "the ship to leave the gate", |app| {
        !is_inside_gate(app, tug)
    });
    assert_eq!(
        sector_of(&app, station),
        Entity::from(position_of(&app, wreck).sector)
    );
    assert_eq!(
        position_of(&app, wreck).sector,
        get::<InSector<Wreck>>(&app, wreck).sector()
    );
    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
}

#[rstest]
fn only_wrecks_inside_gates_are_lost_with_their_ship(#[values(true, false)] in_gate: bool) {
    let mut app = create_app_with_gate();
    let [tug, _, wreck] = find(&mut app);
    run_until(&mut app, 1_000, "the right moment to shoot", |app| {
        is_tugging(app, tug) && is_inside_gate(app, tug) == in_gate
    });
    run_ticks(&mut app, 2);
    app.world_mut()
        .write_message(DestroyShipCommand { ship: tug.into() });
    run_ticks(&mut app, 2);
    let is_gone = app.world().get_entity(wreck).is_err();
    assert_eq!(in_gate, is_gone);
    let id = app.world().resource::<WreckIdMap>().get_id(&wreck.into());
    assert_eq!(in_gate, id.is_none());
    if !in_gate {
        assert!(app.world().get::<TuggedBy>(wreck).is_none());
        assert!(app.world().get::<InSector<Wreck>>(wreck).is_some());
    }
}

/// There's no space for it, and it's going to be recycled anyway.
#[test]
fn cargo_can_be_taken_out_but_not_put_inside() {
    let mut setup = Setup::new();
    setup.add_ship(MOCK_TRANSPORT_SHIP_CONFIG_ID, -50.0, "Ship", HOLD);
    setup.add_wreck(0.0, 5);
    let mut app = setup.universe.build();
    let ship = find_by_name(&mut app, "Ship");
    let wreck = single::<Wreck>(&mut app);
    let mut exchange = |data| {
        let target = TypedEntity::Wreck(wreck.into());
        let task = TaskKind::from(TransferItems::new(target, data));
        command(&mut app, ship, task, TaskInsertionMode::Append);
        app.update();
        run_until(&mut app, 500, "the exchange", |app| is_idle(app, ship));
        [ship, wreck].map(|x| stored(&app, x, IRON))
    };
    assert_eq!([5, 0], exchange(ExchangeWareData::Buy(IRON, 5)));
    assert_eq!([5, 0], exchange(ExchangeWareData::Sell(IRON, 5)));
    // There are still its parts
    assert_eq!(1, wrecks(&mut app));
    let station = count::<With<Station>>(&mut app);
    assert_eq!(0, station);
}
