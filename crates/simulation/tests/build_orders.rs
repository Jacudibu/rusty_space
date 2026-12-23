//! Players may change what's being built at any time.

mod helpers;

use bevy::prelude::{App, Entity};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{ConstructionSite, Sector, Station};
use common::events::BuildOrderChange::{Add, MoveForward, Remove};
use common::events::{BuildOrderChange, ChangeBuildOrderMessage};
use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
use common::simulation_transform::SimulationTransform;
use common::types::persistent_entity_id::PersistentFactionId;
use economy::{BuyOrders, TradeOrder};
use game_data::{
    CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, IRON_ORE_ITEM_ID, ItemId, MOCK_SHIPYARD_MODULE_ID,
    REFINED_METALS_ITEM_ID, REFINED_METALS_PRODUCTION_MODULE_ID, REFINED_METALS_RECIPE_ID,
    SILICA_PRODUCTION_MODULE_ID,
};
use helpers::*;
use persistence::data::ShipBehaviorSaveData;

const METALS: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_ID);
const SILICA: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_ID);
const SHIPYARD: ConstructableModuleId =
    ConstructableModuleId::ShipyardModule(MOCK_SHIPYARD_MODULE_ID);

/// Creates a station and a ship which builds everything on its own, for as long as there are materials.
fn create_app(build_order: Vec<ConstructableModuleId>) -> (App, Entity) {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    let station = universe
        .stations
        .add(left(100.0, 50.0), "Station", PersistentFactionId::next())
        .with_production(
            1,
            REFINED_METALS_PRODUCTION_MODULE_ID,
            REFINED_METALS_RECIPE_ID,
        );
    if !build_order.is_empty() {
        station.with_construction_site(build_order, 0.0);
    }
    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );

    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    (app, station)
}

fn change(app: &mut App, station: Entity, changes: &[BuildOrderChange]) {
    for change in changes {
        app.world_mut().write_message(ChangeBuildOrderMessage {
            station: station.into(),
            change: *change,
        });
    }
    run_ticks(app, 1);
}

fn site(app: &App, station: Entity) -> Option<Entity> {
    get::<Station>(app, station)
        .construction_site
        .map(Entity::from)
}

fn build_order(app: &App, station: Entity) -> Vec<ConstructableModuleId> {
    site(app, station).map_or(Vec::new(), |x| {
        get::<ConstructionSite>(app, x).build_order.clone()
    })
}

fn requested(app: &App, station: Entity, item: ItemId) -> u32 {
    get::<BuyOrders>(app, site(app, station).unwrap())
        .orders()
        .get(&item)
        .map_or(0, |x| x.amount)
}

#[test]
fn finished_stations_can_be_expanded() {
    let (mut app, station) = create_app(vec![]);
    assert_eq!(None, site(&app, station));

    // These arrive at the same time, but there still should be just a single construction site
    change(&mut app, station, &[Add(SHIPYARD), Add(METALS)]);
    assert_eq!(1, count::<IsConstructionSite>(&mut app));
    assert_eq!(vec![SHIPYARD, METALS], build_order(&app, station));
    assert_eq!(500, requested(&app, station, REFINED_METALS_ITEM_ID));
    assert_eq!(100, requested(&app, station, IRON_ORE_ITEM_ID));

    let construction_site = site(&app, station).unwrap();
    assert_eq!(
        get::<SimulationTransform>(&app, station).translation,
        get::<SimulationTransform>(&app, construction_site).translation
    );

    give(&mut app, construction_site, REFINED_METALS_ITEM_ID, 500);
    give(&mut app, construction_site, IRON_ORE_ITEM_ID, 100);
    run_until(&mut app, 5000, "everything to be built", |app| {
        site(app, station).is_none()
    });
    run_ticks(&mut app, 1);

    assert_eq!(0, count::<IsConstructionSite>(&mut app));
    assert_eq!(1, get::<Shipyard>(&app, station).modules.len());
    let production = get::<ProductionFacility>(&app, station);
    assert_eq!(
        2,
        production.modules[&REFINED_METALS_PRODUCTION_MODULE_ID].amount
    );
}

#[test]
fn changes_update_the_required_materials() {
    let (mut app, station) = create_app(vec![METALS, SILICA]);
    assert_eq!(100, requested(&app, station, IRON_ORE_ITEM_ID));
    assert_eq!(100, requested(&app, station, CRYSTAL_ORE_ITEM_ID));

    change(&mut app, station, &[Add(SILICA), Remove(0), Add(SHIPYARD)]);
    assert_eq!(vec![SILICA, SILICA, SHIPYARD], build_order(&app, station));
    assert_eq!(0, requested(&app, station, IRON_ORE_ITEM_ID));
    assert_eq!(200, requested(&app, station, CRYSTAL_ORE_ITEM_ID));
    assert_eq!(500, requested(&app, station, REFINED_METALS_ITEM_ID));

    // Whatever has already been delivered isn't needed anymore
    let construction_site = site(&app, station).unwrap();
    give(&mut app, construction_site, CRYSTAL_ORE_ITEM_ID, 30);
    change(&mut app, station, &[MoveForward(2)]);
    assert_eq!(vec![SILICA, SHIPYARD, SILICA], build_order(&app, station));
    assert_eq!(170, requested(&app, station, CRYSTAL_ORE_ITEM_ID));
}

#[test]
fn modules_in_progress_stay_at_the_front() {
    let (mut app, station) = create_app(vec![METALS, SILICA]);
    let construction_site = site(&app, station).unwrap();
    give(&mut app, construction_site, IRON_ORE_ITEM_ID, 20);
    run_until(&mut app, 2000, "some materials to be used", |app| {
        stored(app, construction_site, IRON_ORE_ITEM_ID) == 0
    });
    let requested_before = requested(&app, station, IRON_ORE_ITEM_ID);
    assert_eq!(80, requested_before);

    change(&mut app, station, &[Remove(0), MoveForward(1)]);
    assert_eq!(vec![METALS, SILICA], build_order(&app, station));
    assert_eq!(requested_before, requested(&app, station, IRON_ORE_ITEM_ID));

    change(&mut app, station, &[Remove(1)]);
    assert_eq!(vec![METALS], build_order(&app, station));
    assert_eq!(requested_before, requested(&app, station, IRON_ORE_ITEM_ID));
}

#[test]
fn removing_all_modules_cancels_construction_without_losing_any_materials() {
    let (mut app, station) = create_app(vec![SILICA]);
    let builder = find_by_name(&mut app, "Builder");
    let construction_site = site(&app, station).unwrap();
    // Not enough to get started, as each step requires 10
    give(&mut app, construction_site, CRYSTAL_ORE_ITEM_ID, 9);
    run_until(&mut app, 2000, "the builder to arrive", |app| {
        let site = get::<ConstructionSite>(app, construction_site);
        !site.construction_ships.is_empty()
    });

    change(&mut app, station, &[Remove(0)]);

    assert_eq!(None, site(&app, station));
    assert_eq!(0, count::<IsConstructionSite>(&mut app));
    let sector = find_sector(&mut app, LEFT_SECTOR);
    assert!(get::<Sector>(&app, sector).construction_sites.is_empty());
    assert_eq!(9, stored(&app, station, CRYSTAL_ORE_ITEM_ID));
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, builder));

    // Starting over should work just fine
    change(&mut app, station, &[Add(SILICA)]);
    assert_eq!(vec![SILICA], build_order(&app, station));
}

/// There's nothing to do, so there shouldn't be an empty construction site.
#[test]
fn changes_without_any_effect_do_not_create_construction_sites() {
    let (mut app, station) = create_app(vec![]);
    change(&mut app, station, &[Remove(0), Add(SILICA), Remove(0)]);
    assert_eq!(None, site(&app, station));
}
