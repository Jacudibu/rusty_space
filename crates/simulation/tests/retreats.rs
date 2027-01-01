//! How ships look after themselves, and where they get repairs and ammunition.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::{DestroyShipCommand, TaskInsertionMode};
use common::components::ship_task::ShipTask;
use common::components::{DockingBay, Health, IsDocked, Owner, Retreat, Ship};
use common::events::{ShipIsInTroubleEvent, Trouble};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID as BUILDER, MOCK_HARVESTING_SHIP_CONFIG_ID as HARVESTER,
    MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER,
    ShipConfigurationComputedStats,
};
use common::session_data::{ShipConfigId, ShipConfigurationManifest, Wars};
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::Repair;
use economy::Inventory;
use game_data::{
    AMMUNITION_ITEM_ID as AMMUNITION, ConstructableModuleId, HYDROGEN_ITEM_ID as HYDROGEN,
    IRON_ORE_ITEM_ID as IRON, REFINED_METALS_PRODUCTION_MODULE_T0_ID, SHIPYARD_MODULE_T0_ID,
};
use helpers::*;
use persistence::data::ShipBehaviorSaveData::{self, Guard, HoldPosition};
use persistence::data::{AutoMineStateSaveData, CelestialKindSaveData};
use rstest::rstest;
use ship_ai::CancelTaskCommand;
use test_utils::test_app::{TestApp, add_ship_template};
use universe_builder::celestial_builder::SectorCelestialBuilder;

const FRIGATE: ShipConfigId = ShipConfigId::from_name("test_frigate");
/// Has a gun that doesn't need any ammunition.
const FRIGATE_PARTS: &[&str] = &["frigate", "beam", "kinetic_gun", "kinetic_gun"];
const FIGHTER: ShipConfigId = ShipConfigId::from_name("test_fighter");
const FIGHTER_PARTS: &[&str] = &["fighter", "kinetic_gun", "kinetic_gun"];
const USUAL_AMMUNITION: u32 = 100;
const PLENTY: u32 = 1_000;

struct TestWar {
    universe: TestApp,
    us: PersistentFactionId,
    them: PersistentFactionId,
}

impl TestWar {
    /// The left sector is where the action is, the right one is the home of the first faction.
    fn new() -> Self {
        let mut universe = create_test_app();
        let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR).with_owner(us);
        let gates = &mut universe.gate_pairs;
        gates.add(left(250.0, 0.0), right(-250.0, 0.0));
        let universe = universe.with_setup(move |app| {
            for (id, parts) in [(FRIGATE, FRIGATE_PARTS), (FIGHTER, FIGHTER_PARTS)] {
                add_ship_template(app, id, us, parts, USUAL_AMMUNITION);
            }
        });
        Self { universe, us, them }
    }

    /// Doesn't have anything in stock.
    fn with_shipyard(mut self) -> Self {
        let stations = &mut self.universe.stations;
        stations
            .add(right(0.0, -200.0), "Shipyard", self.us)
            .with_basic_modules()
            .with_sells(Vec::new())
            .with_shipyard(1, SHIPYARD_MODULE_T0_ID);
        self
    }

    fn with_ship(mut self, config: ShipConfigId, behavior: ShipBehaviorSaveData) -> Self {
        let (ships, position) = (&mut self.universe.ships, left(0.0, 0.0));
        let ship = ships.add(config, position, 0.0, "Ship", behavior, self.us);
        if config == FRIGATE || config == FIGHTER {
            ship.inventory.items = vec![(AMMUNITION, USUAL_AMMUNITION)];
        }
        self
    }

    /// Fires at us if we are at war and close to the center of the left sector.
    fn with_enemy(mut self) -> Self {
        let (ships, position) = (&mut self.universe.ships, left(0.0, 60.0));
        ships.add(FRIGATE, position, 3.0, "Enemy", HoldPosition, self.them);
        self
    }

    fn build(self) -> App {
        let mut app = self.universe.build();
        app.world_mut()
            .resource_mut::<Wars>()
            .start(self.us, self.them);
        app
    }
}

fn stats_of(app: &App, ship: Entity) -> ShipConfigurationComputedStats {
    let config = get::<Ship>(app, ship).config_id();
    let configurations = app.world().resource::<ShipConfigurationManifest>();
    let configuration = configurations.get_by_id(&config).unwrap();
    configuration.computed_stats.clone()
}

fn hull_percentage(app: &App, ship: Entity) -> u32 {
    let health = get::<Health>(app, ship);
    health.hull() * 100 / health.max_hull()
}

fn set_hull_percentage(app: &mut App, ship: Entity, percentage: u32) {
    let stats = stats_of(app, ship);
    let hull = stats.hull_points * percentage / 100;
    let health = Health::new(&stats).with_damage(hull, 0, SimulationTimestamp::MIN);
    app.world_mut().entity_mut(ship).insert(health);
}

/// Enough for exactly this many percent of the hull.
fn deliver_materials_for(app: &mut App, station: Entity, ship: Entity, percentage: u32) {
    let stats = stats_of(app, ship);
    for x in stats.repair_materials(stats.hull_points * percentage / 100) {
        give(app, station, x.item_id, x.amount);
    }
}

fn set_ammunition(app: &mut App, ship: Entity, amount: u32) {
    let current = stored(app, ship, AMMUNITION);
    app.world_mut().resource_scope(
        |world, items: bevy::prelude::Mut<game_data::ItemManifest>| {
            let mut inventory = world.get_mut::<Inventory>(ship).unwrap();
            inventory.remove_item(AMMUNITION, current, &items);
            inventory.add_item(AMMUNITION, amount, &items);
        },
    );
}

fn trouble(app: &mut App, ship: Entity, trouble: Trouble) {
    app.world_mut().write_message(ShipIsInTroubleEvent {
        ship: ship.into(),
        trouble,
    });
    app.update();
}

fn is_retreating(app: &App, ship: Entity) -> bool {
    app.world().get::<Retreat>(ship).is_some()
}

fn is_docked(app: &App, ship: Entity) -> bool {
    app.world().get::<IsDocked>(ship).is_some()
}

fn order_repairs(app: &mut App, ship: Entity, station: Entity) {
    let task = Repair::new(station.into());
    command(app, ship, task, TaskInsertionMode::Append);
    app.update();
}

fn find(app: &mut App) -> [Entity; 2] {
    ["Ship", "Shipyard"].map(|x| find_by_name(app, x))
}

fn finish(app: &mut App, ship: Entity) {
    run_until(app, 5_000, "the ship to be done", |app| {
        is_idle(app, ship) && !is_retreating(app, ship)
    });
}

// Repairs

#[rstest]
#[case::enough_materials(60, 100)]
#[case::some_materials(20, 60)]
#[case::no_materials(0, 40)]
fn shipyards_repair_as_much_as_they_have_materials_for(
    #[case] materials_for: u32,
    #[case] expected: u32,
) {
    let war = TestWar::new().with_shipyard();
    let mut app = war.with_ship(FIGHTER, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, 40);
    deliver_materials_for(&mut app, shipyard, ship, materials_for);

    order_repairs(&mut app, ship, shipyard);
    finish(&mut app, ship);
    let actual = hull_percentage(&app, ship);
    // Due to rounding, the last bit of the materials might be good for a little more
    assert!((expected..expected + 5).contains(&actual), "{actual}");
    for material in stats_of(&app, ship).building_materials {
        assert_eq!(0, stored(&app, shipyard, material.item_id));
    }
    // Others might be waiting
    assert!(!is_docked(&app, ship));
}

#[test]
fn repairs_take_some_time_and_cannot_be_cancelled() {
    let war = TestWar::new().with_shipyard();
    let mut app = war.with_ship(FRIGATE, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, 1);
    deliver_materials_for(&mut app, shipyard, ship, 100);
    order_repairs(&mut app, ship, shipyard);

    let is_active = |app: &App| app.world().get::<ShipTask<Repair>>(ship).is_some();
    run_until(&mut app, 5_000, "the start", |app| is_active(app));
    assert_eq!(1, hull_percentage(&app, ship));
    let task = task_id(&app, ship, 0).unwrap();
    app.world_mut().write_message(CancelTaskCommand {
        entity: ship.into(),
        task,
    });
    // Half as long as building a new one, minus what's still left of the ship
    run_ticks(&mut app, 60);
    assert!(is_active(&app));
    run_ticks(&mut app, 20);
    assert!(!is_active(&app));
    assert_eq!(100, hull_percentage(&app, ship));
}

#[test]
fn nothing_is_taken_if_repairs_are_cancelled_before_they_start() {
    let war = TestWar::new().with_shipyard();
    let mut app = war.with_ship(FIGHTER, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, 50);
    deliver_materials_for(&mut app, shipyard, ship, 100);
    let materials = stats_of(&app, ship).building_materials;
    let stock = |app: &App| -> Vec<u32> {
        let materials = materials.iter();
        materials
            .map(|x| stored(app, shipyard, x.item_id))
            .collect()
    };
    let expected = stock(&app);
    order_repairs(&mut app, ship, shipyard);
    run_ticks(&mut app, 10);
    let task = task_id(&app, ship, 0).unwrap();
    app.world_mut().write_message(CancelTaskCommand {
        entity: ship.into(),
        task,
    });
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, ship));
    assert_eq!(expected, stock(&app));
    assert_eq!(0, get::<DockingBay>(&app, shipyard).dock_queue().count());
}

#[rstest]
#[case::damaged(|_: &mut App, _, _| (), true)]
#[case::not_damaged(|app: &mut App, ship: Entity, _| set_hull_percentage(app, ship, 100), false)]
#[case::other_faction(|app: &mut App, _, shipyard: Entity| {
    let faction_id = PersistentFactionId::next();
    app.world_mut().entity_mut(shipyard).insert(Owner { faction_id });
}, false)]
#[case::no_power(|app: &mut App, _, _| {
    let sector = find_sector(app, RIGHT_SECTOR);
    app.world_mut().entity_mut(sector).remove::<Owner>();
}, false)]
#[case::no_shipyard(|app: &mut App, _, shipyard: Entity| {
    app.world_mut().entity_mut(shipyard).remove::<common::components::shipyard::Shipyard>();
}, false)]
fn not_everyone_does_repairs(
    #[case] change: impl Fn(&mut App, Entity, Entity),
    #[case] expected: bool,
) {
    let war = TestWar::new().with_shipyard();
    let mut app = war.with_ship(TRANSPORTER, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, 50);
    change(&mut app, ship, shipyard);
    order_repairs(&mut app, ship, shipyard);
    assert_eq!(expected, !is_idle(&app, ship));
}

// Retreats of warships

#[test]
fn damaged_ships_are_repaired_and_come_back() {
    let war = TestWar::new().with_shipyard().with_enemy();
    let mut app = war.with_ship(FRIGATE, Guard).build();
    let [ship, shipyard] = find(&mut app);
    deliver_materials_for(&mut app, shipyard, ship, 100);
    give(&mut app, shipyard, AMMUNITION, PLENTY);
    let enemy = find_by_name(&mut app, "Enemy");
    let start = position_of(&app, ship);
    set_hull_percentage(&mut app, ship, 32);

    run_until(&mut app, 1_000, "the retreat", |app| {
        is_retreating(app, ship)
    });
    // It's too late for whatever hits it after that
    assert!((1..30).contains(&hull_percentage(&app, ship)));
    app.world_mut()
        .write_message(DestroyShipCommand { ship: enemy.into() });
    finish(&mut app, ship);
    assert_eq!(100, hull_percentage(&app, ship));
    assert_eq!(USUAL_AMMUNITION, stored(&app, ship, AMMUNITION));
    assert!(distance(&app, ship, start) < 100.0);
}

#[test]
fn ships_without_ammunition_get_some_more() {
    let war = TestWar::new().with_shipyard().with_enemy();
    let mut app = war.with_ship(FIGHTER, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    give(&mut app, shipyard, AMMUNITION, PLENTY);
    set_ammunition(&mut app, ship, 2);
    let enemy = find_by_name(&mut app, "Enemy");

    run_until(&mut app, 100, "the retreat", |app| is_retreating(app, ship));
    assert_eq!(0, stored(&app, ship, AMMUNITION));
    app.world_mut()
        .write_message(DestroyShipCommand { ship: enemy.into() });
    finish(&mut app, ship);
    assert_eq!(USUAL_AMMUNITION, stored(&app, ship, AMMUNITION));
    assert_eq!(find_sector(&mut app, LEFT_SECTOR), sector_of(&app, ship));
}

#[rstest]
#[case::badly_damaged(Trouble::BadlyDamaged, FRIGATE, true, 0, true)]
#[case::nowhere_to_go(Trouble::BadlyDamaged, FRIGATE, false, 0, false)]
#[case::no_ammunition(Trouble::OutOfAmmunition, FIGHTER, true, 0, true)]
#[case::beam_with_ammunition_at_home(Trouble::OutOfAmmunition, FRIGATE, true, PLENTY, true)]
#[case::beam_without_ammunition_at_home(Trouble::OutOfAmmunition, FRIGATE, true, 0, false)]
#[case::attack(Trouble::UnderAttack, FRIGATE, true, PLENTY, false)]
#[case::attack_on_a_civilian(Trouble::UnderAttack, TRANSPORTER, true, 0, true)]
#[case::civilian_without_a_home(Trouble::UnderAttack, TRANSPORTER, false, 0, false)]
fn ships_only_leave_for_a_good_reason(
    #[case] reason: Trouble,
    #[case] ship: ShipConfigId,
    #[case] has_shipyard: bool,
    #[case] ammunition: u32,
    #[case] expected: bool,
) {
    let mut war = TestWar::new().with_ship(ship, HoldPosition);
    if has_shipyard {
        war = war.with_shipyard();
    }
    let mut app = war.build();
    let ship = find_by_name(&mut app, "Ship");
    if has_shipyard {
        let shipyard = find_by_name(&mut app, "Shipyard");
        give(&mut app, shipyard, AMMUNITION, ammunition);
    }
    if reason == Trouble::OutOfAmmunition {
        set_ammunition(&mut app, ship, 0);
    }
    trouble(&mut app, ship, reason);
    assert_eq!(expected, is_retreating(&app, ship));
}

/// Nobody gets to dock if somebody else is already waiting in there.
#[test]
fn ships_wait_outside_until_there_are_enough_materials() {
    let war = TestWar::new().with_shipyard();
    let mut app = war.with_ship(FRIGATE, HoldPosition).build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, 10);
    trouble(&mut app, ship, Trouble::BadlyDamaged);
    run_ticks(&mut app, 1_500);
    assert!(is_retreating(&app, ship) && is_idle(&app, ship));
    assert!(!is_docked(&app, ship));
    let position = position_of(&app, shipyard);
    assert!(distance(&app, ship, position) < 150.0);

    deliver_materials_for(&mut app, shipyard, ship, 100);
    finish(&mut app, ship);
    assert_eq!(100, hull_percentage(&app, ship));
}

/// Even if there's no war at all.
#[rstest]
#[case::badly_damaged(20, 100, Guard, true)]
#[case::scratched(80, 100, Guard, false)]
#[case::low_on_ammunition(100, 40, Guard, true)]
#[case::enough_ammunition(100, 60, Guard, false)]
#[case::waiting_for_orders(20, 40, HoldPosition, false)]
fn idle_guards_use_their_time(
    #[case] hull: u32,
    #[case] ammunition: u32,
    #[case] behavior: ShipBehaviorSaveData,
    #[case] expected: bool,
) {
    let war = TestWar::new().with_shipyard().with_ship(FRIGATE, behavior);
    let mut app = war.universe.build();
    let [ship, shipyard] = find(&mut app);
    set_hull_percentage(&mut app, ship, hull);
    set_ammunition(&mut app, ship, ammunition);
    // Without anybody who's able to help, there's no point in leaving
    run_ticks(&mut app, 50);
    assert!(is_idle(&app, ship) && !is_retreating(&app, ship));

    deliver_materials_for(&mut app, shipyard, ship, 100);
    give(&mut app, shipyard, AMMUNITION, PLENTY);
    run_ticks(&mut app, 50);
    assert_eq!(expected, is_retreating(&app, ship));
    if expected {
        finish(&mut app, ship);
        assert_eq!(100, hull_percentage(&app, ship));
        assert_eq!(USUAL_AMMUNITION, stored(&app, ship, AMMUNITION));
    }
}

// Civilians

#[test]
fn civilians_hide_until_it_is_safe() {
    let mut war = TestWar::new().with_enemy();
    let stations = &mut war.universe.stations;
    let close = stations.add(left(-200.0, 0.0), "Close", war.us);
    close.with_basic_modules();
    let mut app = war
        .with_shipyard()
        .with_ship(TRANSPORTER, HoldPosition)
        .build();
    let ship = find_by_name(&mut app, "Ship");
    let [station, enemy] = ["Close", "Enemy"].map(|x| find_by_name(&mut app, x));
    let start = position_of(&app, ship);

    run_until(&mut app, 1_000, "the ship to hide", |app| {
        is_docked(app, ship)
    });
    let docked_at = get::<IsDocked>(&app, ship).at;
    assert_eq!(station, Entity::from(docked_at));
    let hull = hull_percentage(&app, ship);
    run_ticks(&mut app, 200);
    assert!(is_docked(&app, ship) && is_retreating(&app, ship));
    assert_eq!(hull, hull_percentage(&app, ship));

    app.world_mut()
        .write_message(DestroyShipCommand { ship: enemy.into() });
    finish(&mut app, ship);
    assert!(distance(&app, ship, start) < 100.0);
}

#[rstest]
#[case::trader(TRANSPORTER, ShipBehaviorSaveData::AutoTrade)]
#[case::miner(MINER, ShipBehaviorSaveData::AutoMine { mined_ore: IRON, state: AutoMineStateSaveData::Mining })]
#[case::harvester(HARVESTER, ShipBehaviorSaveData::AutoHarvest { harvested_gas: HYDROGEN, state: AutoMineStateSaveData::Mining })]
#[case::builder(BUILDER, ShipBehaviorSaveData::AutoConstruct)]
fn civilians_avoid_sectors_with_enemies(
    #[case] ship: ShipConfigId,
    #[case] behavior: ShipBehaviorSaveData,
    #[values(true, false)] is_dangerous: bool,
) {
    let mut war = TestWar::new().with_ship(ship, behavior);
    let (us, them) = (war.us, war.them);
    let universe = &mut war.universe;
    let gas_giant = CelestialKindSaveData::GasGiant {
        resources: vec![HYDROGEN],
    };
    let sectors = &mut universe.sectors;
    let home = sectors.add(hexx::Hex::new(0, 1));
    home.with_owner(us)
        .with_celestial(SectorCelestialBuilder::new(
            gas_giant,
            Vec2::new(0.0, 200.0),
        ));
    let field = hexx::Hex::new(-1, 0);
    let sectors = &mut universe.sectors;
    sectors
        .add(field)
        .with_asteroids(stationary_iron_asteroid(PLENTY, Vec2::new(0.0, 100.0)));
    let at = |sector, x, y| {
        common::types::local_hex_position::LocalHexPosition::new(sector, Vec2::new(x, y))
    };
    let home = hexx::Hex::new(0, 1);
    let gates = &mut universe.gate_pairs;
    gates.add(left(0.0, 250.0), at(home, 0.0, -250.0));
    gates.add(left(-250.0, 0.0), at(field, 250.0, 0.0));
    let stations = &mut universe.stations;
    let module = ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);
    stations
        .add(at(home, -200.0, 0.0), "Seller", us)
        .with_basic_modules()
        .with_sells(vec![IRON])
        .with_construction_site(vec![module]);
    stations
        .add(left(0.0, -200.0), "Buyer", us)
        .with_basic_modules()
        .with_buys(vec![IRON]);
    if is_dangerous {
        for (i, sector) in [home, field].into_iter().enumerate() {
            let (name, position) = (format!("Enemy {i}"), at(sector, 0.0, 0.0));
            let ships = &mut universe.ships;
            ships.add(FIGHTER, position, 0.0, name, HoldPosition, them);
        }
    }
    let mut app = war.build();
    let [ship, seller] = ["Ship", "Seller"].map(|x| find_by_name(&mut app, x));
    give(&mut app, seller, IRON, 50);

    // The first plans were made before the war has started
    if let Some(task) = task_id(&app, ship, 0) {
        app.world_mut().write_message(CancelTaskCommand {
            entity: ship.into(),
            task,
        });
    }
    run_ticks(&mut app, 50);
    assert_eq!(is_dangerous, is_idle(&app, ship));
}
