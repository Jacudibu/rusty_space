//! Stations of two factions which are at war with each other.

use bevy::prelude::{App, Entity};
use common::commands::{DestroyStationCommand, TaskInsertionMode};
use common::components::production_facility::ProductionFacility;
use common::components::{
    CargoCrate, ConstructionSite, Health, IsDocked, Owner, SimulationScale, Station,
};
use common::constants;
use common::session_data::{ShipConfigId, Wars};
use common::simulation_time::SimulationTimestamp;
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use common::types::entity_wrappers::{ConstructionSiteEntity, StationEntity, TypedEntity};
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::{Attack, DockAtEntity, ExchangeWares};
use economy::ExchangeWareData;
use game_data::{
    AMMUNITION_ITEM_ID, ConstructableModuleId, IRON_ORE_ITEM_ID, SHIPYARD_MODULE_T0_ID,
    SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID,
};
use persistence::data::ShipBehaviorSaveData;
use persistence::data::ShipBehaviorSaveData::{Guard, HoldPosition};
use rstest::rstest;
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use test_utils::helpers::*;
use test_utils::test_app::{TestApp, add_ship_template};

const FIGHTER: &[&str] = &["fighter", "kinetic_gun", "kinetic_gun"];
/// Doesn't have to face anybody.
const TURRET: &[&str] = &["large_transport", "kinetic_gun"];

/// Our ship and their station are close to each other.
fn create_war(ship: &'static [&str], behavior: ShipBehaviorSaveData) -> App {
    let mut universe = TestApp::default().with_one_tick_per_update();
    universe.add_plugins((SimulationPlugin, ShipAiPlugin));
    let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
    universe.sectors.add(LEFT_SECTOR).with_owner(them);

    let config = ShipConfigId::from_name(&ship.join(" "));
    let ships = &mut universe.ships;
    let new_ship = ships.add(config, left(0.0, 0.0), 0.0, "Ship", behavior, us);
    new_ship.inventory.items = vec![(AMMUNITION_ITEM_ID, 100)];
    universe
        .stations
        .add(left(0.0, 200.0), "Station", them)
        .with_basic_modules()
        .with_production(1, SILICA_PRODUCTION_MODULE_T0_ID, SILICA_RECIPE_T0_ID)
        .with_construction_site(vec![ConstructableModuleId::ShipyardModule(
            SHIPYARD_MODULE_T0_ID,
        )]);
    let mut app = universe
        .with_setup(move |app| add_ship_template(app, config, us, ship, 100))
        .build();
    app.world_mut().resource_mut::<Wars>().start(us, them);
    app
}

fn find(app: &mut App) -> [Entity; 2] {
    ["Ship", "Station"].map(|x| find_by_name(app, x))
}

fn attack(app: &mut App, ship: Entity, station: Entity) {
    let target = TypedEntity::Station(station.into());
    let task = Attack {
        target,
        pursue: true,
    };
    command(app, ship, task, TaskInsertionMode::Append);
}

/// It has only just been hit, so nobody starts to repair it.
fn set_hull(app: &mut App, station: Entity, hull: u32) {
    let health = get::<Health>(app, station).clone();
    let health = health.with_damage(hull, 0, SimulationTimestamp::from(1_000_000));
    app.world_mut().entity_mut(station).insert(health);
}

fn is_gone(app: &App, station: Entity) -> bool {
    app.world().get_entity(station).is_err()
}

/// Without waiting for anybody to fire at it.
fn destroy(app: &mut App, station: Entity) {
    // Pressing a button twice shouldn't be an issue
    for _ in 0..2 {
        app.world_mut().write_message(DestroyStationCommand {
            station: station.into(),
        });
    }
    app.update();
    assert!(is_gone(app, station));
}

#[rstest]
#[case::weapons(FIGHTER)]
#[case::turrets(TURRET)]
fn stations_are_destroyed_once_somebody_asks_for_it(#[case] ship: &'static [&str]) {
    let mut app = create_war(ship, HoldPosition);
    let [ship, station] = find(&mut app);
    let position = position_of(&app, station);
    let ids = app.world().resource::<StationIdMap>();
    let entity = StationEntity::from(station);
    let id = *ids.get_id(&entity).unwrap();
    let site = get::<Station>(&app, station).construction_site.unwrap();
    set_hull(&mut app, station, 200);

    attack(&mut app, ship, station);
    run_until(&mut app, 1_000, "the station to be destroyed", |app| {
        is_gone(app, station)
    });
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, ship));

    let world = app.world();
    assert!(world.resource::<StationIdMap>().get_entity(&id).is_none());
    let site_id = world.resource::<ConstructionSiteIdMap>().get_id(&site);
    assert!(site_id.is_none());
    assert_eq!(0, count::<bevy::prelude::With<ConstructionSite>>(&mut app));

    // It didn't have any goods, but modules are made of something
    let cargo_crate = single::<CargoCrate>(&mut app);
    assert_eq!(position, position_of(&app, cargo_crate));
}

#[test]
fn stations_can_take_a_lot() {
    let mut app = create_war(FIGHTER, HoldPosition);
    let [ship, station] = find(&mut app);
    attack(&mut app, ship, station);
    run_until(&mut app, 1_000, "the first hit", |app| {
        get::<Health>(app, station).missing_hull() > 0
    });
    run_ticks(&mut app, 300);
    let health = get::<Health>(&app, station);
    assert!(health.hull() > health.max_hull() * 9 / 10);
}

#[rstest]
#[case::guards(Guard, true)]
#[case::others(HoldPosition, false)]
fn only_guards_attack_stations_on_their_own(
    #[case] behavior: ShipBehaviorSaveData,
    #[case] expected: bool,
) {
    let mut app = create_war(TURRET, behavior);
    let [ship, station] = find(&mut app);
    run_ticks(&mut app, 300);
    assert_eq!(expected, !is_idle(&app, ship));
    let has_been_hit = get::<Health>(&app, station).missing_hull() > 0;
    assert_eq!(expected, has_been_hit);
}

#[test]
fn attacks_stop_once_the_station_is_ours() {
    let mut app = create_war(FIGHTER, HoldPosition);
    let [ship, station] = find(&mut app);
    attack(&mut app, ship, station);
    run_ticks(&mut app, 10);
    assert!(!is_idle(&app, ship));

    let faction_id = get::<Owner>(&app, ship).faction_id;
    app.world_mut()
        .entity_mut(station)
        .insert(Owner { faction_id });
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, ship));
}

#[test]
fn docked_ships_survive() {
    let mut app = create_war(FIGHTER, HoldPosition);
    let [ship, station] = find(&mut app);
    let target = TypedEntity::Station(station.into());
    let dock = DockAtEntity { target };
    command(&mut app, ship, dock, TaskInsertionMode::Append);
    run_until(&mut app, 1_000, "the ship to dock", |app| {
        app.world().get::<IsDocked>(ship).is_some() && is_idle(app, ship)
    });
    let position = position_of(&app, station);

    destroy(&mut app, station);
    assert!(app.world().get::<IsDocked>(ship).is_none());
    assert_eq!(1.0, get::<SimulationScale>(&app, ship).scale);
    assert_eq!(position, position_of(&app, ship));

    // It's still able to go somewhere else
    let destination = move_to(position.sector.into(), bevy::math::Vec2::ZERO);
    command(&mut app, ship, destination, TaskInsertionMode::Append);
    run_until(&mut app, 1_000, "the ship to arrive", |app| {
        is_idle(app, ship)
            && position_of(app, ship).local_position.length()
                < constants::DOCKING_DISTANCE_TO_STATION
    });
}

/// No matter what they are up to, ships must not wait for somebody who isn't there anymore.
#[test]
fn everybody_else_moves_on() {
    for ticks in (0..400).step_by(10) {
        let mut app = create_war(FIGHTER, HoldPosition);
        let [ship, station] = find(&mut app);
        let faction_id = get::<Owner>(&app, ship).faction_id;
        app.world_mut()
            .entity_mut(station)
            .insert(Owner { faction_id });
        give(&mut app, station, IRON_ORE_ITEM_ID, 10);
        let trade = ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 10);
        let trade = ExchangeWares::new(TypedEntity::Station(station.into()), trade);
        command(&mut app, ship, trade, TaskInsertionMode::Append);
        run_ticks(&mut app, ticks);

        destroy(&mut app, station);
        run_until(&mut app, 200, "the ship to move on", |app| {
            is_idle(app, ship)
        });
        assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID), "{ticks}");
        assert!(app.world().get::<IsDocked>(ship).is_none(), "{ticks}");
        assert_eq!(1.0, get::<SimulationScale>(&app, ship).scale, "{ticks}");
    }
}

#[test]
fn production_stops() {
    let mut app = create_war(FIGHTER, HoldPosition);
    let [_, station] = find(&mut app);
    for item in ["crystal_ore_item", "energy_cell_item"] {
        give(&mut app, station, game_data::ItemId::from_name(item), 1_000);
    }
    run_until(&mut app, 100, "the production to start", |app| {
        let modules = &get::<ProductionFacility>(app, station).modules;
        modules.values().any(|x| !x.running_recipes.is_empty())
    });
    destroy(&mut app, station);
    // Finished recipes are looked up by their station
    run_ticks(&mut app, 100);
}

#[test]
fn every_module_adds_hull_points() {
    let mut app = create_war(FIGHTER, HoldPosition);
    let [_, station] = find(&mut app);
    let before = get::<Health>(&app, station).max_hull();
    assert!(before > constants::BASE_HULL_POINTS_OF_STATIONS);
    set_hull(&mut app, station, before - 1_000);

    let site: ConstructionSiteEntity = get::<Station>(&app, station).construction_site.unwrap();
    let mut site = app
        .world_mut()
        .get_mut::<ConstructionSite>(site.into())
        .unwrap();
    site.build_power_of_colony = 1_000_000;
    let site = Entity::from(get::<Station>(&app, station).construction_site.unwrap());
    let demand: Vec<_> = get::<economy::BuyOrders>(&app, site)
        .orders
        .iter()
        .map(|(item, x)| (*item, x.amount))
        .collect();
    for (item, amount) in demand {
        give(&mut app, site, item, amount);
    }
    run_until(&mut app, 1_000, "the shipyard to be built", |app| {
        get::<Station>(app, station).construction_site.is_none()
    });
    run_ticks(&mut app, 2);
    let health = get::<Health>(&app, station);
    assert!(health.max_hull() > before);
    assert_eq!(1_000, health.missing_hull());
}
