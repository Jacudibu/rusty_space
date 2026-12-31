//! Builders repair stations once the fight is over.

mod helpers;

use bevy::prelude::{App, Entity};
use common::components::{ConstructionSite, Health, Station};
use common::constants;
use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::entity_wrappers::StationEntity;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::PersistentFactionId;
use economy::{BuyOrders, Inventory};
use game_data::{ConstructableModuleId, ItemId, SHIPYARD_MODULE_T0_ID};
use helpers::*;
use persistence::data::ShipBehaviorSaveData;

const SHIPYARD: ConstructableModuleId =
    ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);

/// A station with a builder nearby.
fn create_app(queue: Vec<ConstructableModuleId>) -> (App, Entity) {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    let station = universe
        .stations
        .add(left(0.0, 100.0), "Station", faction)
        .with_basic_modules();
    if !queue.is_empty() {
        station.with_construction_site(queue);
    }
    universe.ships.add(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        0.0,
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
        faction,
    );
    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    (app, station)
}

fn health(app: &App, station: Entity) -> &Health {
    get::<Health>(app, station)
}

/// Somebody has just fired at it.
fn damage(app: &mut App, station: Entity, damage: u32) {
    let now = app.world().resource::<SimulationTime>().now();
    let last_hit = now.add_milliseconds(0);
    set_hull(app, station, |hull| hull - damage, last_hit);
}

/// The fight has been over for ages.
fn old_damage(app: &mut App, station: Entity, damage: u32) {
    set_hull(app, station, |hull| hull - damage, SimulationTimestamp::MIN);
}

fn set_hull(
    app: &mut App,
    station: Entity,
    change: impl Fn(u32) -> u32,
    last_hit: SimulationTimestamp,
) {
    let health = health(app, station).clone();
    let hull = change(health.hull());
    let health = health.with_damage(hull, 0, last_hit);
    app.world_mut().entity_mut(station).insert(health);
}

fn site(app: &App, station: Entity) -> Option<Entity> {
    let site = get::<Station>(app, station).construction_site;
    site.map(Entity::from)
}

fn missing_materials(app: &App, site: Entity) -> Vec<(ItemId, u32)> {
    let orders = get::<BuyOrders>(app, site).orders.iter();
    orders.map(|(item, x)| (*item, x.amount)).collect()
}

fn deliver_everything(app: &mut App, site: Entity) {
    for (item, amount) in missing_materials(app, site) {
        give(app, site, item, amount);
    }
}

fn is_repaired(app: &App, station: Entity) -> bool {
    health(app, station).missing_hull() == 0
}

#[test]
fn builders_repair_damaged_stations() {
    let (mut app, station) = create_app(Vec::new());
    run_ticks(&mut app, 20);
    assert_eq!(None, site(&app, station), "There's nothing to repair");

    let max_hull = health(&app, station).max_hull();
    old_damage(&mut app, station, max_hull / 2);
    run_ticks(&mut app, 1);
    let construction_site = site(&app, station).unwrap();
    let materials = missing_materials(&app, construction_site);
    assert!(!materials.is_empty());

    // Builders can't do anything without materials
    run_ticks(&mut app, 300);
    assert_eq!(max_hull / 2, health(&app, station).missing_hull());

    deliver_everything(&mut app, construction_site);
    run_until(&mut app, 10_000, "the first repairs", |app| {
        health(app, station).missing_hull() < max_hull / 2
    });
    assert!(!is_repaired(&app, station), "This takes a while");
    run_until(&mut app, 10_000, "the station to be repaired", |app| {
        is_repaired(app, station)
    });
    run_ticks(&mut app, 2);

    assert_eq!(None, site(&app, station));
    assert_eq!(0, count::<IsConstructionSite>(&mut app));
    // Exactly the materials it has asked for
    let inventory = get::<Inventory>(&app, station);
    for (item, _) in materials {
        assert!(inventory.get(&item).is_none_or(|x| x.current == 0));
    }
    let builder = find_by_name(&mut app, "Builder");
    assert!(is_idle(&app, builder));
}

#[test]
fn nobody_repairs_anything_during_a_fight() {
    let (mut app, station) = create_app(Vec::new());
    let calm = constants::SHIELD_RECHARGE_DELAY as usize * constants::TICKS_PER_SECOND as usize;
    let calm = calm / 1_000;
    for _ in 0..3 {
        damage(&mut app, station, 100);
        run_ticks(&mut app, calm - 5);
        assert_eq!(None, site(&app, station));
    }
    run_ticks(&mut app, 10);
    assert!(site(&app, station).is_some());
    let repairs = |app: &App, x: Entity| {
        let repairs = get::<ConstructionSite>(app, x).repairs.as_ref();
        repairs.map(|x| x.hull_points)
    };
    let construction_site = site(&app, station).unwrap();
    assert_eq!(Some(300), repairs(&app, construction_site));

    // Whatever happens after that is taken care of once this is done
    old_damage(&mut app, station, 1_000);
    deliver_everything(&mut app, construction_site);
    run_until(&mut app, 5_000, "the first repairs to be done", |app| {
        health(app, station).missing_hull() == 1_000
    });
    run_ticks(&mut app, 2);
    let construction_site = site(&app, station).unwrap();
    assert_eq!(Some(1_000), repairs(&app, construction_site));
}

#[test]
fn repairs_come_before_new_modules() {
    let (mut app, station) = create_app(vec![SHIPYARD]);
    let construction_site = site(&app, station).unwrap();
    let materials = missing_materials(&app, construction_site);
    old_damage(&mut app, station, 5_000);
    run_ticks(&mut app, 1);
    assert_eq!(Some(construction_site), site(&app, station));
    let total = |x: &[(ItemId, u32)]| x.iter().map(|(_, amount)| amount).sum::<u32>();
    let with_repairs = missing_materials(&app, construction_site);
    assert!(total(&with_repairs) > total(&materials));

    deliver_everything(&mut app, construction_site);
    run_until(&mut app, 10_000, "the station to be repaired", |app| {
        is_repaired(app, station)
    });
    run_ticks(&mut app, 1);
    let current = get::<ConstructionSite>(&app, construction_site);
    assert_eq!(None, current.repairs);
    assert_eq!(1, current.build_order.len());
    // There's still enough for the new module
    run_until(&mut app, 20_000, "the shipyard to be built", |app| {
        site(app, station).is_none()
    });
    assert!(is_repaired(&app, station));
}

#[test]
fn repairs_continue_if_nobody_wants_new_modules_anymore() {
    let (mut app, station) = create_app(vec![SHIPYARD]);
    old_damage(&mut app, station, 5_000);
    run_ticks(&mut app, 1);
    let construction_site = site(&app, station).unwrap();
    let queued = get::<ConstructionSite>(&app, construction_site).build_order[0];
    app.world_mut()
        .write_message(common::commands::ChangeModulesCommand {
            station: StationEntity::from(station),
            changes: ModuleChanges {
                amounts: [(SHIPYARD, 0)].into(),
                cancelled: [queued.id].into(),
                ..Default::default()
            },
        });
    run_ticks(&mut app, 2);
    let current = get::<ConstructionSite>(&app, construction_site);
    assert!(current.build_order.is_empty());

    let expected = current.repairs.as_ref().unwrap().remaining_materials();
    let actual = missing_materials(&app, construction_site);
    assert_eq!(expected, actual.into_iter().collect());
    deliver_everything(&mut app, construction_site);
    run_until(&mut app, 10_000, "the station to be repaired", |app| {
        site(app, station).is_none()
    });
    assert!(is_repaired(&app, station));
}
