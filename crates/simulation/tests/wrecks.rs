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
    WreckRecycling,
};
use common::constants;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipConfigurationManifest,
};
use common::types::entity_id_map::WreckIdMap;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
use common::types::ship_role::ShipRole;
use common::types::ship_tasks::{RecycleWreck, TransferItems};
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY, IRON_ORE_ITEM_ID as IRON, ItemId,
    RECYCLING_MODULE_T1_ID, RecyclingModuleManifest, ShipSize,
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

fn is_done(app: &App, station: Entity) -> bool {
    get::<WreckRecycling>(app, station).is_idle()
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
    assert_eq!(Some(station), pulled_by(&app, wreck));
    let position_of_station = position_of(&app, station);
    let distance_to_station = distance(&app, wreck, position_of_station);
    assert!(
        distance_to_station <= constants::TRACTOR_BEAM_RANGE_OF_STATIONS,
        "{distance_to_station}"
    );
    assert!(distance_to_station > constants::DISTANCE_TO_HAND_OVER_WRECKS);
    app.update();
    assert_eq!(engine, *get::<Engine>(&app, tug));
    run_until(&mut app, 50, "the wreck to arrive", |app| {
        !is_done(app, station)
    });
    assert!(app.world().get_entity(wreck).is_err());
    let ids = app.world().resource::<WreckIdMap>();
    assert!(ids.get_id(&wreck.into()).is_none());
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
    assert!(is_done(&app, station));
    run_until(&mut app, 50, "the wreck to arrive", |app| {
        !is_done(app, station)
    });
    let total = get::<WreckRecycling>(&app, station).remaining_items();
    assert_eq!(expected_items(5).values().sum::<u32>(), total);
    assert_eq!(0, wrecks(&mut app));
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

/// Players might have told the ship to go there for a reason.
#[test]
fn dropped_wrecks_belong_to_the_station_the_ship_was_told_to_go_to() {
    let mut setup = Setup::new();
    setup.add_station(left(150.0, 0.0), "Station", 1_000);
    setup.add_station(left(95.0, 35.0), "On the way", 1_000);
    setup.add_ship(TUG_SHIP_CONFIG_ID, -100.0, "Tug", HOLD);
    setup.add_wreck(0.0, 0);
    let mut app = setup.universe.build();
    let [tug, station, wreck] = find(&mut app);
    let other = find_by_name(&mut app, "On the way");
    recycle(&mut app, tug, wreck, station);
    run_until(&mut app, 2_000, "the ship to drop it", |app| {
        pulled_by(app, wreck).is_some()
    });
    assert_eq!(Some(station), pulled_by(&app, wreck));
    let [to_station, to_other] = [station, other].map(|x| {
        let position = position_of(&app, x);
        distance(&app, wreck, position)
    });
    assert!(to_other < to_station, "{to_other} {to_station}");
    run_until(&mut app, 100, "the delivery", |app| !is_done(app, station));
    assert!(is_done(&app, other));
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
    run_until(&mut app, 100, "the delivery", |app| {
        assert!(app.world().get::<TuggedBy>(wreck).is_none());
        !is_done(app, station)
    });
    app.update();
    let recycler = find_by_name(&mut app, "Recycler");
    assert!(is_idle(&app, tug) && is_idle(&app, recycler));
}

#[test]
fn recycling_takes_energy_and_returns_the_parts() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, _] = find(&mut app);
    let expected = expected_items(5);
    let energy = stored(&app, station, ENERGY);

    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
    let total = get::<WreckRecycling>(&app, station).remaining_items();
    assert_eq!(expected.values().sum::<u32>(), total);
    for item in expected.keys() {
        assert_eq!(0, stored(&app, station, *item));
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
    let [_, station, _] = find(&mut app);
    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
    run_ticks(&mut app, 300);
    let recycling = get::<WreckRecycling>(&app, station);
    assert_eq!((1, 0), (recycling.wrecks.len(), recycling.runs.len()));

    give(&mut app, station, ENERGY, 500);
    run_until(&mut app, 2_000, "the wreck to be taken apart", |app| {
        is_done(app, station)
    });
}

#[test]
fn items_wait_until_there_is_enough_space() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, _] = find(&mut app);
    let expected = expected_items(5);
    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
    let capacity = get::<Inventory>(&app, station).capacity();
    let set_capacity = |app: &mut App, capacity| {
        let mut inventory = app.world_mut().get_mut::<Inventory>(station).unwrap();
        inventory.set_capacity(capacity);
    };
    set_capacity(&mut app, 0);
    run_ticks(&mut app, 500);
    let recycling = get::<WreckRecycling>(&app, station);
    assert_eq!(1, recycling.runs.len());
    let total: u32 = expected.values().sum();
    assert_eq!(total, recycling.remaining_items());

    set_capacity(&mut app, capacity);
    run_until(&mut app, 2_000, "the wreck to be taken apart", |app| {
        is_done(app, station)
    });
    for (item, amount) in expected {
        assert_eq!(amount, stored(&app, station, item));
    }
}

/// Everything that hasn't been recovered yet is still there for the next module.
#[test]
fn torn_down_modules_give_back_what_they_were_working_on() {
    let mut app = create_app(RECYCLE, 1_000);
    let [_, station, _] = find(&mut app);
    run_until(&mut app, 2_000, "the delivery", |app| {
        !is_done(app, station)
    });
    app.update();
    let energy = stored(&app, station, ENERGY);
    let recycling = get::<WreckRecycling>(&app, station);
    assert_eq!(1, recycling.runs.len());
    let total = recycling.remaining_items();

    app.world_mut().write_message(TearDownModuleCommand {
        station: station.into(),
        module: ConstructableModuleId::RecyclingModule(RECYCLING_MODULE_T1_ID),
    });
    run_ticks(&mut app, 50);
    let recycling = get::<WreckRecycling>(&app, station);
    assert!(recycling.runs.is_empty());
    assert_eq!(total, recycling.remaining_items());
    let modules = app.world().resource::<RecyclingModuleManifest>();
    let used = modules[RECYCLING_MODULE_T1_ID].energy_cells;
    assert_eq!(energy + used, stored(&app, station, ENERGY));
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
    assert!(is_done(&app, far));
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
    assert!(is_done(&app, close));
    // The remaining one is next, even though it's far away
    run_until(&mut app, 500, "the next task", |app| !is_idle(app, tug));

    app.world_mut().write_message(DestroyStationCommand {
        station: far.into(),
    });
    run_until(&mut app, 500, "the ship to notice that", |app| {
        is_idle(app, tug) && role_of(app, tug) == ShipRole::HoldPosition
    });
    assert_eq!(1, wrecks(&mut app));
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
