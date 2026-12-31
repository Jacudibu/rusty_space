//! What ships do as a part of a fleet.

mod helpers;

use bevy::prelude::{App, Entity, Mut, Name, Vec2};
use common::commands::{
    ChangeShipOrdersCommand, ShipOrderChange, SupplyFleetsCommand, TaskInsertionMode,
};
use common::components::ship_behavior::ShipBehavior;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, Health, IsDocked, Retreat, Ship};
use common::events::{InventoryForProductionChangedEvent, ShipIsInTroubleEvent, Trouble};
use common::session_data::ship_configs::{
    MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER, ShipConfigurationComputedStats,
};
use common::session_data::{
    Fleet, FleetId, FleetOrder, Fleets, ShipConfigId, ShipConfigurationManifest, Wars,
};
use common::simulation_time::SimulationTimestamp;
use common::types::entity_id_map::{SectorIdMap, ShipIdMap};
use common::types::entity_wrappers::{StationEntity, TypedEntity};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId, PersistentShipId,
};
use common::types::ship_behaviors::{FleetBehavior, FleetReserveBehavior};
use common::types::ship_role::{CurrentShipRole, ShipRole};
use common::types::ship_tasks::DockAtEntity;
use economy::Inventory;
use game_data::{AMMUNITION_ITEM_ID as AMMUNITION, ItemManifest, SHIPYARD_MODULE_T0_ID};
use helpers::*;
use persistence::data::ShipBehaviorSaveData::HoldPosition;
use rstest::rstest;
use ship_ai::{ChangeRoleCommand, ResupplyFleetCommand};
use std::num::NonZeroU32;
use test_utils::test_app::{TestApp, add_ship_template};

const FIGHTER: ShipConfigId = ShipConfigId::from_name("test_fighter");
const FIGHTER_PARTS: &[&str] = &["fighter", "kinetic_gun", "kinetic_gun"];
const DESTROYER: ShipConfigId = ShipConfigId::from_name("test_destroyer");
const DESTROYER_PARTS: &[&str] = &["destroyer", "missile_launcher", "missile_launcher"];
/// Doesn't do much harm, so fights take a while.
const TARGET: ShipConfigId = ShipConfigId::from_name("test_target");
const TARGET_PARTS: &[&str] = &["fighter", "pea_shooter"];
const PLENTY: u32 = 100;

struct Setup {
    universe: TestApp,
    us: PersistentFactionId,
    them: PersistentFactionId,
}

impl Setup {
    fn new() -> Self {
        let mut universe = create_test_app();
        let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
        universe.sectors.add(LEFT_SECTOR).with_owner(us);
        universe.sectors.add(RIGHT_SECTOR);
        let gates = &mut universe.gate_pairs;
        gates.add(left(400.0, 0.0), right(-400.0, 0.0));
        let universe = universe.with_setup(move |app| {
            for (id, parts) in [
                (FIGHTER, FIGHTER_PARTS),
                (DESTROYER, DESTROYER_PARTS),
                (TARGET, TARGET_PARTS),
            ] {
                add_ship_template(app, id, us, parts, PLENTY);
            }
        });
        Self { universe, us, them }
    }

    fn with_ship(
        mut self,
        name: &str,
        faction: PersistentFactionId,
        config: ShipConfigId,
        position: LocalHexPosition,
    ) -> Self {
        let ships = &mut self.universe.ships;
        let ship = ships.add(config, position, 0.0, name, HoldPosition, faction);
        ship.inventory.items = vec![(AMMUNITION, PLENTY)];
        self
    }

    fn with_ours(self, name: &str, config: ShipConfigId, position: LocalHexPosition) -> Self {
        let us = self.us;
        self.with_ship(name, us, config, position)
    }

    fn with_enemy(self, name: &str, position: LocalHexPosition) -> Self {
        let them = self.them;
        self.with_ship(name, them, TARGET, position)
    }

    fn with_station(mut self, faction: PersistentFactionId, position: LocalHexPosition) -> Self {
        let stations = &mut self.universe.stations;
        stations
            .add(position, "Station", faction)
            .with_basic_modules()
            .with_sells(Vec::new())
            .with_shipyard(1, SHIPYARD_MODULE_T0_ID);
        self
    }

    /// All of our ships are part of the same fleet.
    fn build(self) -> (App, FleetId) {
        let (us, them) = (self.us, self.them);
        let mut app = self.universe.build();
        app.world_mut().resource_mut::<Wars>().start(us, them);
        let fleet = create_fleet(&mut app, us);
        let mut ships = app
            .world_mut()
            .query::<(Entity, &Ship, &common::components::Owner)>();
        let ours = ships.iter(app.world()).filter(|x| x.2.faction_id == us);
        let ours: Vec<_> = ours.map(|(entity, ..)| entity).collect();
        for ship in ours {
            join(&mut app, ship, fleet);
        }
        app.update();
        (app, fleet)
    }
}

fn create_fleet(app: &mut App, owner: PersistentFactionId) -> FleetId {
    let mut next_ids = app.world_mut().resource_mut::<NextPersistentIds>();
    let mut ids = std::mem::take(&mut *next_ids);
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let fleet = fleets.create(owner, "Fleet".into(), &mut ids);
    app.insert_resource(ids);
    fleet
}

fn change_role(app: &mut App, ship: Entity, role: ShipRole) {
    app.world_mut().write_message(ChangeRoleCommand {
        entity: ship.into(),
        role,
        cancel_tasks: true,
    });
}

fn join(app: &mut App, ship: Entity, fleet: FleetId) {
    change_role(app, ship, ShipRole::Fleet(fleet));
}

fn give_order(app: &mut App, fleet: FleetId, order: FleetOrder) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    fleets
        .get_mut(fleet)
        .unwrap()
        .add_order(order, TaskInsertionMode::Prepend);
}

fn fleet(app: &App, fleet: FleetId) -> &Fleet {
    app.world().resource::<Fleets>().get(fleet).unwrap()
}

fn ships<const N: usize>(app: &mut App, names: [&str; N]) -> [Entity; N] {
    names.map(|x| find_by_name(app, x))
}

fn id_of(app: &App, ship: Entity) -> PersistentShipId {
    get::<Ship>(app, ship).id()
}

fn exists(app: &mut App, name: &str) -> bool {
    let mut names = app.world_mut().query::<&Name>();
    names.iter(app.world()).any(|x| x.as_str() == name)
}

fn is_with_fleet(app: &App, ship: Entity) -> bool {
    get::<ShipBehavior<FleetBehavior>>(app, ship).is_with_fleet
}

fn is_retreating(app: &App, ship: Entity) -> bool {
    app.world().get::<Retreat>(ship).is_some()
}

fn stats_of(app: &App, ship: Entity) -> ShipConfigurationComputedStats {
    let config = get::<Ship>(app, ship).config_id();
    let configurations = app.world().resource::<ShipConfigurationManifest>();
    let configuration = configurations.get_by_id(&config).unwrap();
    configuration.computed_stats.clone()
}

fn damage(app: &mut App, ship: Entity, hull_percentage: u32) {
    let stats = stats_of(app, ship);
    let hull = stats.hull_points * hull_percentage / 100;
    let health = Health::new(&stats).with_damage(hull, 0, SimulationTimestamp::MIN);
    app.world_mut().entity_mut(ship).insert(health);
}

#[test]
fn everybody_arrives_at_the_same_time() {
    let setup = Setup::new()
        .with_ours("Slow", DESTROYER, left(-400.0, 0.0))
        .with_ours("Fast 1", FIGHTER, left(-400.0, 100.0))
        .with_ours("Fast 2", FIGHTER, left(-400.0, -100.0));
    let (mut app, fleet_id) = setup.build();
    let [slow, fast, _] = ships(&mut app, ["Slow", "Fast 1", "Fast 2"]);

    give_order(&mut app, fleet_id, FleetOrder::Move(right(300.0, 0.0)));
    run_until(&mut app, 5_000, "a fighter to get to the gate", |app| {
        sector_of(app, fast) != sector_of(app, slow)
    });
    // It takes the destroyer a while to accelerate and to turn around
    run_ticks(&mut app, 100);
    assert_eq!(sector_of(&app, fast), sector_of(&app, slow));

    run_until(&mut app, 5_000, "all of them to arrive", |app| {
        fleet(app, fleet_id).order().is_none()
    });
    for ship in ships(&mut app, ["Slow", "Fast 1", "Fast 2"]) {
        let center = app
            .world()
            .resource::<common::types::entity_id_map::SectorIdMap>();
        let center = right(300.0, 0.0).to_sector_position(center);
        assert!(distance(&app, ship, center) < 150.0);
    }
    let positions = ships(&mut app, ["Slow", "Fast 1", "Fast 2"]);
    let positions = positions.map(|x| position_of(&app, x).local_position);
    assert!(positions[0].distance(positions[1]) > 5.0);
    assert!(positions[1].distance(positions[2]) > 5.0);
}

#[test]
fn moving_fleets_ignore_their_enemies() {
    let setup = Setup::new()
        .with_ours("Ship", FIGHTER, left(-400.0, 0.0))
        .with_enemy("Enemy", left(-400.0, 450.0));
    let (mut app, fleet_id) = setup.build();
    let [ship] = ships(&mut app, ["Ship"]);
    give_order(&mut app, fleet_id, FleetOrder::Move(right(0.0, 0.0)));
    run_until(&mut app, 2_000, "the fleet to arrive", |app| {
        fleet(app, fleet_id).order().is_none()
    });
    assert_eq!(find_sector(&mut app, RIGHT_SECTOR), sector_of(&app, ship));
    assert!(exists(&mut app, "Enemy"));
}

#[test]
fn clearing_a_sector_leaves_nobody_behind() {
    let mut setup = Setup::new()
        .with_ours("Slow", DESTROYER, left(300.0, 0.0))
        .with_ours("Fast 1", FIGHTER, left(300.0, 100.0))
        .with_ours("Fast 2", FIGHTER, left(300.0, -100.0))
        .with_enemy("Enemy", right(200.0, 0.0))
        .with_enemy("Bystander", left(-450.0, -200.0));
    let them = setup.them;
    setup = setup.with_station(them, right(200.0, 200.0));
    let (mut app, fleet_id) = setup.build();
    let order = FleetOrder::Clear(right(0.0, 0.0));
    // They would attack everyone in their own sector until then
    give_order(&mut app, fleet_id, order.clone());
    app.update();
    let [station] = ships(&mut app, ["Station"]);
    damage_station(&mut app, station);

    run_until(&mut app, 10_000, "the sector to be cleared", |app| {
        *fleet(app, fleet_id).order().unwrap() != order
    });
    let defend = FleetOrder::Defend(right(0.0, 0.0));
    assert_eq!(Some(&defend), fleet(&app, fleet_id).order());
    assert!(!exists(&mut app, "Enemy"));
    assert!(!exists(&mut app, "Station"));
    assert!(exists(&mut app, "Bystander"));
}

/// Destroying an entire station takes forever.
fn damage_station(app: &mut App, station: Entity) {
    let health = get::<Health>(app, station).clone();
    let health = health.with_damage(100, 0, SimulationTimestamp::MIN);
    app.world_mut().entity_mut(station).insert(health);
}

#[test]
fn defenders_attack_whoever_comes_in() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, right(0.0, 0.0))
        .with_ours("Ship 2", FIGHTER, right(0.0, 50.0))
        .with_enemy("Enemy", left(0.0, 0.0));
    let (mut app, fleet_id) = setup.build();
    let [ship, enemy] = ships(&mut app, ["Ship 1", "Enemy"]);
    let order = FleetOrder::Defend(right(100.0, 0.0));
    give_order(&mut app, fleet_id, order.clone());
    run_ticks(&mut app, 300);
    assert!(is_idle(&app, ship));
    assert!(exists(&mut app, "Enemy"));

    let sector = find_sector(&mut app, RIGHT_SECTOR);
    let task = move_to(sector, Vec2::new(-100.0, 200.0));
    command(&mut app, enemy, task, TaskInsertionMode::Append);
    run_until(&mut app, 3_000, "the enemy to be destroyed", |app| {
        !exists(app, "Enemy")
    });
    run_until(&mut app, 1_000, "the ship to return", |app| {
        is_idle(app, ship)
    });
    assert_eq!(sector, sector_of(&app, ship));
    assert_eq!(Some(&order), fleet(&app, fleet_id).order());
}

#[test]
fn escorts_follow_and_protect_a_ship() {
    let mut setup = Setup::new()
        .with_ours("Escort 1", FIGHTER, left(0.0, 0.0))
        .with_ours("Escort 2", FIGHTER, left(0.0, 50.0));
    let neutral = PersistentFactionId::next();
    setup = setup.with_ship("Friend", neutral, DESTROYER, left(100.0, 0.0));
    setup = setup.with_enemy("Enemy", right(200.0, 200.0));
    let (mut app, fleet_id) = setup.build();
    let [escort, friend] = ships(&mut app, ["Escort 1", "Friend"]);
    let order = FleetOrder::Escort(id_of(&app, friend));
    give_order(&mut app, fleet_id, order);

    let sector = find_sector(&mut app, RIGHT_SECTOR);
    command(
        &mut app,
        friend,
        move_to(sector, Vec2::ZERO),
        TaskInsertionMode::Append,
    );
    run_until(&mut app, 3_000, "the enemy to be destroyed", |app| {
        !exists(app, "Enemy")
    });
    run_until(&mut app, 2_000, "everyone to be close again", |app| {
        distance(app, escort, position_of(app, friend)) < 50.0
    });

    // Nobody knows what to do after that, so they just wait
    let destroy = common::commands::DestroyShipCommand {
        ship: friend.into(),
    };
    app.world_mut().write_message(destroy);
    run_ticks(&mut app, 30);
    assert_eq!(None, fleet(&app, fleet_id).order());
    assert!(is_idle(&app, escort));
}

#[test]
fn new_ships_catch_up_with_their_fleet() {
    let setup = Setup::new()
        .with_ours("Leader", DESTROYER, right(0.0, 0.0))
        .with_ours("Recruit", FIGHTER, left(-400.0, 0.0));
    let (mut app, fleet_id) = setup.build();
    let [leader, recruit] = ships(&mut app, ["Leader", "Recruit"]);
    app.update();
    assert!(is_with_fleet(&app, leader));
    assert!(!is_with_fleet(&app, recruit));

    // The fleet is on its way, and won't wait for anyone
    give_order(&mut app, fleet_id, FleetOrder::Defend(right(400.0, 0.0)));
    run_until(&mut app, 2_000, "the recruit to catch up", |app| {
        is_with_fleet(app, recruit)
    });
    run_until(&mut app, 2_000, "the recruit to arrive", |app| {
        is_idle(app, recruit) && is_idle(app, leader)
    });
    assert!(distance(&app, recruit, position_of(&app, leader)) < 150.0);
}

#[rstest]
#[case::badly_damaged(Trouble::BadlyDamaged)]
#[case::out_of_ammunition(Trouble::OutOfAmmunition)]
fn retreats_are_up_to_the_fleet(
    #[case] trouble: Trouble,
    #[values(true, false)] is_reloading: bool,
    #[values(true, false)] is_retreating_allowed: bool,
) {
    let setup = Setup::new().with_ours("Ship", FIGHTER, right(0.0, 0.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [ship] = ships(&mut app, ["Ship"]);
    {
        let mut fleets = app.world_mut().resource_mut::<Fleets>();
        let supplies = &mut fleets.get_mut(fleet_id).unwrap().supplies;
        supplies.is_reloading = is_reloading;
        supplies.is_retreating = is_retreating_allowed;
    }
    match trouble {
        Trouble::BadlyDamaged => damage(&mut app, ship, 10),
        _ => lose_ammunition(&mut app, ship),
    }
    app.world_mut().write_message(ShipIsInTroubleEvent {
        ship: ship.into(),
        trouble,
    });
    run_ticks(&mut app, 50);
    let is_allowed = match trouble {
        Trouble::BadlyDamaged => is_retreating_allowed,
        _ => is_reloading,
    };
    assert_eq!(is_allowed, is_retreating(&app, ship));
}

fn lose_ammunition(app: &mut App, ship: Entity) {
    let current = stored(app, ship, AMMUNITION);
    app.world_mut()
        .resource_scope(|world, items: Mut<ItemManifest>| {
            let mut inventory = world.get_mut::<Inventory>(ship).unwrap();
            inventory.remove_item(AMMUNITION, current, &items);
        });
}

#[test]
fn repaired_ships_return_to_wherever_their_fleet_is() {
    let setup = Setup::new()
        .with_ours("Leader", DESTROYER, right(0.0, 0.0))
        .with_ours("Ship", FIGHTER, right(50.0, 0.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [leader, ship, station] = ships(&mut app, ["Leader", "Ship", "Station"]);
    let stats = stats_of(&app, ship);
    for x in stats.repair_materials(stats.hull_points) {
        give(&mut app, station, x.item_id, x.amount);
    }
    damage(&mut app, ship, 10);
    run_until(&mut app, 100, "the ship to leave", |app| {
        is_retreating(app, ship)
    });
    app.update();
    assert!(!is_with_fleet(&app, ship));

    give_order(&mut app, fleet_id, FleetOrder::Move(right(400.0, 100.0)));
    run_until(&mut app, 5_000, "the ship to return", |app| {
        is_with_fleet(app, ship) && is_idle(app, ship)
    });
    let health = get::<Health>(&app, ship);
    assert_eq!(health.max_hull(), health.hull());
    run_ticks(&mut app, 300);
    assert_eq!(sector_of(&app, leader), sector_of(&app, ship));
}

#[test]
fn ships_wait_for_orders_after_their_fleet_is_gone() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, left(0.0, 0.0))
        .with_ours("Ship 2", FIGHTER, left(0.0, 50.0));
    let (mut app, fleet_id) = setup.build();
    let [first, second] = ships(&mut app, ["Ship 1", "Ship 2"]);
    give_order(&mut app, fleet_id, FleetOrder::Move(right(0.0, 0.0)));
    run_ticks(&mut app, 20);
    assert!(!is_idle(&app, first));

    // One of them leaves on its own, which doesn't change anything for the other one
    change_role(&mut app, second, ShipRole::Guard);
    run_ticks(&mut app, 3);
    assert_eq!(ShipRole::Guard, role_of(&app, second));
    assert!(is_idle(&app, second));
    assert!(!is_idle(&app, first));

    app.world_mut().resource_mut::<Fleets>().disband(fleet_id);
    run_ticks(&mut app, 3);
    assert_eq!(ShipRole::HoldPosition, role_of(&app, first));
    assert!(is_idle(&app, first));
    assert!(app.world().resource::<ShipIdMap>().id_to_entity().len() == 2);
}

#[test]
fn civilians_cannot_join() {
    let setup = Setup::new().with_ours("Ship", TRANSPORTER, left(0.0, 0.0));
    let (mut app, _) = setup.build();
    let [ship] = ships(&mut app, ["Ship"]);
    assert_eq!(ShipRole::HoldPosition, role_of(&app, ship));
}

fn plan(app: &mut App, fleet: FleetId, ships: &[(ShipConfigId, u32)]) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let ships = ships.iter().map(|(id, amount)| (id.id, *amount));
    fleets.get_mut(fleet).unwrap().set_wanted_ships(ships);
}

fn request_ships(app: &mut App, fleet: FleetId, is_requesting_ships: bool) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let supplies = &mut fleets.get_mut(fleet).unwrap().supplies;
    supplies.is_requesting_ships = is_requesting_ships;
}

fn role(app: &mut App, ship: Entity) -> ShipRole {
    let mut roles = app.world_mut().query::<CurrentShipRole>();
    roles.get(app.world(), ship).unwrap().get()
}

/// Enough for several of these ships.
fn give_materials(app: &mut App, station: Entity, config: ShipConfigId, ships: u32) {
    let configurations = app.world().resource::<ShipConfigurationManifest>();
    let stats = &configurations.get_by_id(&config).unwrap().computed_stats;
    for x in stats.required_materials.clone() {
        give(app, station, x.item_id, x.amount * ships);
    }
    let message = InventoryForProductionChangedEvent::new(station);
    app.world_mut().write_message(message);
}

/// Who the ships that are under construction are for.
fn in_progress(app: &App, station: Entity) -> Vec<(ShipConfigId, Option<FleetId>)> {
    let modules = get::<Shipyard>(app, station).modules.values();
    let ships = modules.flat_map(|x| &x.active);
    ships.map(|x| (x.ship_config, x.fleet)).collect()
}

fn supply_fleets(app: &mut App, station: Entity, is_enabled: bool) {
    let station = station.into();
    app.world_mut().write_message(SupplyFleetsCommand {
        station,
        is_enabled,
    });
}

#[test]
fn only_the_reserve_joins_fleets_on_its_own() {
    let setup = Setup::new()
        .with_ours("Leader", DESTROYER, right(0.0, 0.0))
        .with_ours("Idle", FIGHTER, right(50.0, 0.0))
        .with_ours("Guard", FIGHTER, right(50.0, 50.0))
        .with_ours("Far", FIGHTER, left(-400.0, 0.0))
        .with_ours("Close", FIGHTER, right(300.0, 0.0))
        .with_ours("Other", DESTROYER, left(0.0, 0.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 200.0)).build();
    let [idle, guard, far, close, other, station] = ships(
        &mut app,
        ["Idle", "Guard", "Far", "Close", "Other", "Station"],
    );
    for (ship, role) in [
        (idle, ShipRole::HoldPosition),
        (guard, ShipRole::Guard),
        (far, ShipRole::FleetReserve),
        (close, ShipRole::FleetReserve),
        (other, ShipRole::FleetReserve),
    ] {
        change_role(&mut app, ship, role);
    }
    give_materials(&mut app, station, FIGHTER, 1);
    plan(&mut app, fleet_id, &[(DESTROYER, 1), (FIGHTER, 1)]);
    run_ticks(&mut app, 30);
    let in_fleet = ShipRole::Fleet(fleet_id);
    let roles = [idle, guard, far, close, other].map(|x| role(&mut app, x));
    let reserve = ShipRole::FleetReserve;
    let expected = [
        ShipRole::HoldPosition,
        ShipRole::Guard,
        reserve,
        in_fleet,
        reserve,
    ];
    assert_eq!(expected, roles);
    assert!(is_idle(&app, far));
    // There's no reason to build something that's already there
    assert!(in_progress(&app, station).is_empty());

    run_until(&mut app, 2_000, "the ship to arrive", |app| {
        is_with_fleet(app, close)
    });
    assert!(!get::<ShipBehavior<FleetBehavior>>(&app, close).is_replacement);
}

#[test]
fn spare_ships_stay_until_someone_else_needs_them() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, left(0.0, 0.0))
        .with_ours("Ship 2", FIGHTER, left(0.0, 50.0))
        .with_ours("Ship 3", FIGHTER, left(0.0, 100.0));
    let us = setup.us;
    let (mut app, first) = setup.build();
    let all = ships(&mut app, ["Ship 1", "Ship 2", "Ship 3"]);
    let count = |app: &mut App, fleet| {
        run_ticks(app, 30);
        let roles = all.map(|x| role(app, x));
        roles
            .iter()
            .filter(|x| **x == ShipRole::Fleet(fleet))
            .count()
    };

    // Nobody has decided what the first one needs, so it keeps everyone
    let second = create_fleet(&mut app, us);
    plan(&mut app, second, &[(FIGHTER, 3)]);
    assert_eq!(3, count(&mut app, first));

    plan(&mut app, second, &[(DESTROYER, 3)]);
    plan(&mut app, first, &[(FIGHTER, 1)]);
    assert_eq!(3, count(&mut app, first));

    plan(&mut app, second, &[(FIGHTER, 3)]);
    assert_eq!(1, count(&mut app, first));
    assert_eq!(2, count(&mut app, second));
}

#[test]
fn shipyards_replace_missing_ships() {
    let setup = Setup::new().with_ours("Leader", DESTROYER, right(0.0, 0.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [station] = ships(&mut app, ["Station"]);
    give_materials(&mut app, station, FIGHTER, 3);
    plan(&mut app, fleet_id, &[(DESTROYER, 1), (FIGHTER, 2)]);

    supply_fleets(&mut app, station, false);
    run_ticks(&mut app, 30);
    assert!(in_progress(&app, station).is_empty());

    supply_fleets(&mut app, station, true);
    run_ticks(&mut app, 20);
    let expected = vec![(FIGHTER, Some(fleet_id))];
    assert_eq!(expected, in_progress(&app, station));

    let count_present = |app: &mut App| {
        let mut ships = app.world_mut().query::<&ShipBehavior<FleetBehavior>>();
        let present = ships.iter(app.world()).filter(|x| x.is_with_fleet);
        present.count()
    };
    run_until(&mut app, 10_000, "everyone to arrive", |app| {
        count_present(app) == 3
    });
    run_ticks(&mut app, 100);
    assert!(in_progress(&app, station).is_empty());
    assert_eq!(3, count::<IsShip>(&mut app));
}

#[test]
fn orders_of_players_come_first() {
    let setup = Setup::new().with_ours("Leader", DESTROYER, left(100.0, 0.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [station] = ships(&mut app, ["Station"]);
    let order = ShipOrderChange::Add {
        template: TARGET.id,
        amount: NonZeroU32::MIN,
    };
    app.world_mut().write_message(ChangeShipOrdersCommand {
        station: station.into(),
        change: order,
    });
    plan(&mut app, fleet_id, &[(DESTROYER, 1), (FIGHTER, 1)]);
    app.update();
    give_materials(&mut app, station, TARGET, 1);
    run_ticks(&mut app, 20);
    assert_eq!(vec![(TARGET, None)], in_progress(&app, station));
}

#[test]
fn nobody_flies_to_fleets_without_requests() {
    let setup = Setup::new()
        .with_ours("Leader", DESTROYER, right(400.0, 0.0))
        .with_ours("Replacement", FIGHTER, left(-400.0, 0.0))
        .with_ours("Volunteer", FIGHTER, left(-400.0, 50.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [replacement, volunteer, station] =
        ships(&mut app, ["Replacement", "Volunteer", "Station"]);
    change_role(&mut app, replacement, ShipRole::FleetReserve);
    give_materials(&mut app, station, FIGHTER, 1);
    let wanted = [(DESTROYER, 1), (FIGHTER, 3)];
    plan(&mut app, fleet_id, &wanted);
    run_until(&mut app, 50, "the ship to leave", |app| {
        in_progress(app, station).len() == 1 && !is_idle(app, replacement)
    });
    assert_eq!(ShipRole::Fleet(fleet_id), role(&mut app, replacement));

    request_ships(&mut app, fleet_id, false);
    run_ticks(&mut app, 5);
    assert_eq!(ShipRole::FleetReserve, role(&mut app, replacement));
    assert!(is_idle(&app, replacement));
    // The player told this one to join
    assert_eq!(ShipRole::Fleet(fleet_id), role(&mut app, volunteer));

    let reserve = |app: &mut App| {
        let mut ships = app
            .world_mut()
            .query::<&ShipBehavior<FleetReserveBehavior>>();
        ships.iter(app.world()).count()
    };
    run_until(&mut app, 2_000, "the ship to be built", |app| {
        reserve(app) == 2
    });
    request_ships(&mut app, fleet_id, true);
    run_ticks(&mut app, 20);
    assert_eq!(0, reserve(&mut app));
}

#[test]
fn ships_for_disbanded_fleets_end_up_in_the_reserve() {
    let setup = Setup::new();
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [station] = ships(&mut app, ["Station"]);
    give_materials(&mut app, station, FIGHTER, 1);
    plan(&mut app, fleet_id, &[(FIGHTER, 1)]);
    run_ticks(&mut app, 20);
    assert_eq!(1, in_progress(&app, station).len());

    app.world_mut().resource_mut::<Fleets>().disband(fleet_id);
    run_until(&mut app, 2_000, "the ship to be built", |app| {
        count::<IsShip>(app) == 1
    });
    let mut ships = app.world_mut().query::<(Entity, &Ship)>();
    let (ship, _) = ships.single(app.world()).unwrap();
    run_ticks(&mut app, 5);
    assert_eq!(ShipRole::FleetReserve, role(&mut app, ship));
}

/// The fleet might have been about to tell them something else.
#[test]
fn whoever_leaves_does_not_follow_anymore() {
    let setup = Setup::new()
        .with_ours("Leader", DESTROYER, right(0.0, 0.0))
        .with_ours("Ship", FIGHTER, left(-400.0, 0.0));
    let (mut app, _) = setup.build();
    let [ship] = ships(&mut app, ["Ship"]);
    change_role(&mut app, ship, ShipRole::HoldPosition);
    run_ticks(&mut app, 5);
    assert!(is_idle(&app, ship));
}

fn queue_order(app: &mut App, fleet: FleetId, order: FleetOrder) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let fleet = fleets.get_mut(fleet).unwrap();
    fleet.add_order(order, TaskInsertionMode::Append);
}

#[test]
fn everyone_goes_after_the_same_target() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, left(300.0, 0.0))
        .with_ours("Ship 2", FIGHTER, left(300.0, 50.0))
        .with_enemy("Target", right(200.0, 400.0))
        .with_enemy("Bystander", right(200.0, -400.0));
    let (mut app, fleet_id) = setup.build();
    let [first, second, target] = ships(&mut app, ["Ship 1", "Ship 2", "Target"]);
    let order = FleetOrder::Attack(id_of(&app, target).into());
    give_order(&mut app, fleet_id, order.clone());
    run_ticks(&mut app, 5);
    for ship in [first, second] {
        let Some(TaskKind::Attack { data }) = get::<TaskQueue>(&app, ship).kinds().last() else {
            panic!("Not everyone attacks");
        };
        assert_eq!(TypedEntity::Ship(target.into()), data.target);
    }
    run_until(&mut app, 5_000, "the target to be destroyed", |app| {
        fleet(app, fleet_id).order() != Some(&order)
    });
    assert_eq!(None, fleet(&app, fleet_id).order());
    assert!(!exists(&mut app, "Target"));
    assert!(exists(&mut app, "Bystander"));
}

#[test]
fn nobody_attacks_a_friend() {
    let setup = Setup::new()
        .with_ours("Ship", FIGHTER, left(300.0, 0.0))
        .with_enemy("Target", right(200.0, 400.0));
    let (us, them) = (setup.us, setup.them);
    let (mut app, fleet_id) = setup.build();
    let [ship, target] = ships(&mut app, ["Ship", "Target"]);
    let order = FleetOrder::Attack(id_of(&app, target).into());
    give_order(&mut app, fleet_id, order);
    run_ticks(&mut app, 5);
    assert!(!is_idle(&app, ship));
    let mut wars = app.world_mut().resource_mut::<Wars>();
    *wars = Wars::default();
    assert!(!wars.are_enemies(us, them));
    app.update();
    assert_eq!(None, fleet(&app, fleet_id).order());
}

/// Whoever is inside a station can't be attacked, so the station has to go first.
#[test]
fn targets_can_not_hide_forever() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, left(300.0, 0.0))
        .with_ours("Ship 2", FIGHTER, left(300.0, 50.0))
        .with_enemy("Target", right(200.0, 100.0));
    let them = setup.them;
    let setup = setup.with_station(them, right(200.0, 0.0));
    let (mut app, fleet_id) = setup.build();
    let [target, station] = ships(&mut app, ["Target", "Station"]);
    let dock = DockAtEntity {
        target: StationEntity::from(station).into(),
    };
    command(&mut app, target, dock, TaskInsertionMode::Append);
    run_until(&mut app, 1_000, "the target to dock", |app| {
        app.world().get::<IsDocked>(target).is_some()
    });
    damage_station(&mut app, station);

    let order = FleetOrder::Attack(id_of(&app, target).into());
    give_order(&mut app, fleet_id, order.clone());
    run_until(&mut app, 5_000, "the station to be destroyed", |app| {
        !exists(app, "Station")
    });
    assert!(exists(&mut app, "Target"));
    assert_eq!(Some(&order), fleet(&app, fleet_id).order());
    run_until(&mut app, 5_000, "the target to be destroyed", |app| {
        !exists(app, "Target")
    });
}

#[test]
fn orders_are_done_one_after_another() {
    let setup = Setup::new()
        .with_ours("Ship 1", FIGHTER, left(300.0, 0.0))
        .with_ours("Ship 2", FIGHTER, left(300.0, 50.0))
        .with_enemy("Target", right(200.0, 400.0))
        .with_enemy("Bystander", right(200.0, -400.0));
    let (mut app, fleet_id) = setup.build();
    let [ship, target] = ships(&mut app, ["Ship 1", "Target"]);
    let orders = [
        FleetOrder::Attack(id_of(&app, target).into()),
        FleetOrder::Clear(right(0.0, 0.0)),
        FleetOrder::Move(left(-300.0, 0.0)),
        FleetOrder::Defend(left(300.0, 0.0)),
    ];
    for order in &orders {
        queue_order(&mut app, fleet_id, order.clone());
    }
    for (i, order) in orders.iter().enumerate() {
        run_until(&mut app, 8_000, "the next order", |app| {
            fleet(app, fleet_id).order() == Some(order)
        });
        assert_eq!(orders.len() - i, fleet(&app, fleet_id).orders().len());
        assert_eq!(i < 1, exists(&mut app, "Target"));
        assert_eq!(i < 2, exists(&mut app, "Bystander"));
    }
    let sector_ids = app.world().resource::<SectorIdMap>();
    let destination = left(300.0, 0.0).to_sector_position(sector_ids);
    run_until(&mut app, 2_000, "the fleet to get there", |app| {
        is_idle(app, ship) && distance(app, ship, destination) < 150.0
    });
}

fn resupply(app: &mut App, fleet: FleetId) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    fleets.get_mut(fleet).unwrap().start_resupply();
    app.world_mut()
        .write_message(ResupplyFleetCommand { fleet });
}

#[test]
fn everyone_waits_until_the_fleet_is_as_good_as_new() {
    let setup = Setup::new()
        .with_ours("Fine", DESTROYER, right(0.0, 0.0))
        .with_ours("Damaged 1", FIGHTER, right(50.0, 0.0))
        .with_ours("Damaged 2", FIGHTER, right(50.0, 50.0))
        .with_ours("Damaged 3", FIGHTER, right(50.0, 100.0))
        .with_ours("Used", FIGHTER, right(0.0, 50.0));
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [fine, used, station] = ships(&mut app, ["Fine", "Used", "Station"]);
    let damaged = ships(&mut app, ["Damaged 1", "Damaged 2", "Damaged 3"]);
    let stats = stats_of(&app, damaged[0]);
    for x in stats.repair_materials(stats.hull_points) {
        give(&mut app, station, x.item_id, 3 * x.amount);
    }
    give(&mut app, station, AMMUNITION, PLENTY);
    // None of that would be a reason to leave, and usually, nobody would be allowed to
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let supplies = &mut fleets.get_mut(fleet_id).unwrap().supplies;
    supplies.is_reloading = false;
    supplies.is_retreating = false;
    for ship in damaged {
        damage(&mut app, ship, 70);
    }
    app.world_mut()
        .resource_scope(|world, items: Mut<ItemManifest>| {
            let mut inventory = world.get_mut::<Inventory>(used).unwrap();
            inventory.remove_item(AMMUNITION, PLENTY / 5, &items);
        });
    queue_order(&mut app, fleet_id, FleetOrder::Defend(right(400.0, 0.0)));
    run_ticks(&mut app, 3);

    resupply(&mut app, fleet_id);
    app.update();
    assert!(!is_retreating(&app, fine));
    for ship in damaged.into_iter().chain([used]) {
        assert!(is_retreating(&app, ship));
    }
    let everyone = damaged.into_iter().chain([used, fine]);
    run_until(&mut app, 8_000, "everyone to return", |app| {
        !fleet(app, fleet_id).is_resupplying()
    });
    for ship in everyone.clone() {
        assert!(is_with_fleet(&app, ship));
        assert_eq!(0, get::<Health>(&app, ship).missing_hull());
        assert_eq!(PLENTY, stored(&app, ship, AMMUNITION));
        assert!(app.world().get::<IsDocked>(ship).is_none());
    }
    // It has waited for them, and now it continues
    let sector_ids = app.world().resource::<SectorIdMap>();
    let destination = right(400.0, 0.0).to_sector_position(sector_ids);
    assert!(distance(&app, fine, destination) > 200.0);
    run_until(&mut app, 2_000, "everyone to get there", |app| {
        let mut ships = everyone.clone();
        ships.all(|x| distance(app, x, destination) < 150.0)
    });
}

/// With a single docking bay, whoever is done has to make some space for the others.
#[test]
fn an_entire_fleet_fits_into_a_single_docking_bay() {
    let names = ["Ship 1", "Ship 2", "Ship 3", "Ship 4", "Ship 5", "Ship 6"];
    let mut setup = Setup::new();
    for (i, name) in names.into_iter().enumerate() {
        setup = setup.with_ours(name, FIGHTER, left(100.0, 20.0 * i as f32));
    }
    let us = setup.us;
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [station] = ships(&mut app, ["Station"]);
    app.world_mut()
        .get_mut::<DockingBay>(station)
        .unwrap()
        .capacity = 1;
    let ships = ships(&mut app, names);
    let stats = stats_of(&app, ships[0]);
    for x in stats.repair_materials(stats.hull_points) {
        give(&mut app, station, x.item_id, 10 * x.amount);
    }
    for ship in ships {
        damage(&mut app, ship, 50);
    }
    resupply(&mut app, fleet_id);
    run_until(&mut app, 8_000, "everyone to be repaired", |app| {
        !fleet(app, fleet_id).is_resupplying()
    });
    for ship in ships {
        assert_eq!(0, get::<Health>(&app, ship).missing_hull());
    }
}

#[test]
fn nobody_waits_for_a_fleet_that_can_not_be_helped() {
    let setup = Setup::new()
        .with_ours("Damaged", FIGHTER, right(50.0, 0.0))
        .with_ours("Fine", FIGHTER, right(50.0, 50.0));
    let us = setup.us;
    // There are no materials in there
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [damaged] = ships(&mut app, ["Damaged"]);
    damage(&mut app, damaged, 70);
    resupply(&mut app, fleet_id);
    app.update();
    assert!(!fleet(&app, fleet_id).is_resupplying());
    assert!(!is_retreating(&app, damaged));
}

#[rstest]
#[case::careful(90)]
#[case::usual(30)]
fn fleets_decide_when_to_retreat(#[case] limit: u32) {
    let mut setup = Setup::new().with_ours("Ship", FIGHTER, right(0.0, 0.0));
    let (us, them) = (setup.us, setup.them);
    for (name, y) in [("Enemy 1", 0.0), ("Enemy 2", 50.0), ("Enemy 3", -50.0)] {
        setup = setup.with_ship(name, them, FIGHTER, right(150.0, y));
    }
    let (mut app, fleet_id) = setup.with_station(us, left(0.0, 0.0)).build();
    let [ship] = ships(&mut app, ["Ship"]);
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    fleets.get_mut(fleet_id).unwrap().supplies.retreat_below = limit;
    for enemy in ships(&mut app, ["Enemy 1", "Enemy 2", "Enemy 3"]) {
        change_role(&mut app, enemy, ShipRole::Guard);
    }
    // Almost, but not yet
    damage(&mut app, ship, limit + 5);
    run_ticks(&mut app, 3);
    assert!(!is_retreating(&app, ship));
    run_until(&mut app, 2_000, "the ship to retreat", |app| {
        is_retreating(app, ship)
    });
    assert!(get::<Health>(&app, ship).is_badly_damaged(limit));
}
