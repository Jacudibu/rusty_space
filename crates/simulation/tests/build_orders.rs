//! Players may change what's being built at any time.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::commands::{ChangeModulesCommand, TaskInsertionMode};
use common::components::production_facility::ProductionFacility;
use common::components::ship_task::ShipTask;
use common::components::shipyard::Shipyard;
use common::components::{
    ConstructionSite, DockingBay, Guns, IsDocked, Sector, SectorContents, Station,
};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_wrappers::TypedEntity;
use common::types::map_layout::MapLayout;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::queued_module::QueuedModule;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::{AwaitingSignal, Construct, ExchangeWares};
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{
    CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, DOCKING_MODULE_T0_ID, DefenseModuleId,
    IRON_ORE_ITEM_ID, ItemId, ProducerId, ProductionModuleId,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID, SHIPYARD_MODULE_T0_ID,
    SILICA_ITEM_ID, SILICA_PRODUCTION_MODULE_T0_ID, STORAGE_MODULE_T0_ID, StorageModuleId,
};
use helpers::*;
use persistence::data::{CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::IndividualSectorBuilder;

const METALS: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);
const SILICA: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID);
const SHIPYARD: ConstructableModuleId =
    ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);

const STORAGE: ConstructableModuleId = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
const DOCKING: ConstructableModuleId = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);

/// Creates a station and a ship which builds everything on its own, for as long as there are materials.
fn create_app(build_order: Vec<ConstructableModuleId>) -> (App, Entity) {
    create_app_with(build_order, |_| {})
}

fn create_app_with(
    build_order: Vec<ConstructableModuleId>,
    change_sector: impl FnOnce(&mut IndividualSectorBuilder),
) -> (App, Entity) {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    let sector = universe.sectors.add(LEFT_SECTOR);
    change_sector(sector.with_owner(faction));
    let station = universe
        .stations
        .add(left(100.0, 50.0), "Station", faction)
        .with_basic_modules()
        .with_production(
            1,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    if !build_order.is_empty() {
        station.with_construction_site(build_order);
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

/// How many modules of each kind there should be in the end, and which ones should be built first.
fn change_with_order(
    app: &mut App,
    station: Entity,
    amounts: &[(ConstructableModuleId, u32)],
    build_order: &[ConstructableModuleId],
) {
    app.world_mut().write_message(ChangeModulesCommand {
        station: station.into(),
        changes: ModuleChanges {
            amounts: amounts.iter().copied().collect(),
            build_order: build_order.to_vec(),
            cancelled: Default::default(),
        },
    });
    run_ticks(app, 1);
}

fn change(app: &mut App, station: Entity, amounts: &[(ConstructableModuleId, u32)]) {
    change_with_order(app, station, amounts, &[]);
}

fn site(app: &App, station: Entity) -> Option<Entity> {
    get::<Station>(app, station)
        .construction_site
        .map(Entity::from)
}

fn queued_modules(app: &App, station: Entity) -> Vec<QueuedModule> {
    site(app, station).map_or(Vec::new(), |x| {
        get::<ConstructionSite>(app, x).build_order.clone()
    })
}

fn build_order(app: &App, station: Entity) -> Vec<ConstructableModuleId> {
    let modules = queued_modules(app, station);
    modules.iter().map(|x| x.module).collect()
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
    for (module, amount) in [(SHIPYARD, 1), (METALS, 2)] {
        app.world_mut().write_message(ChangeModulesCommand {
            station: station.into(),
            changes: ModuleChanges {
                amounts: [(module, amount)].into(),
                ..Default::default()
            },
        });
    }
    run_ticks(&mut app, 1);
    assert_eq!(1, count::<IsConstructionSite>(&mut app));
    assert_eq!(vec![SHIPYARD, METALS], build_order(&app, station));
    assert_eq!(300, requested(&app, station, IRON_ORE_ITEM_ID));
    assert_eq!(100, requested(&app, station, CRYSTAL_ORE_ITEM_ID));

    let construction_site = site(&app, station).unwrap();
    assert_eq!(
        position_of(&app, station),
        position_of(&app, construction_site)
    );

    give(&mut app, construction_site, IRON_ORE_ITEM_ID, 300);
    give(&mut app, construction_site, CRYSTAL_ORE_ITEM_ID, 100);
    run_until(&mut app, 5000, "everything to be built", |app| {
        site(app, station).is_none()
    });
    run_ticks(&mut app, 1);

    assert_eq!(0, count::<IsConstructionSite>(&mut app));
    assert_eq!(1, get::<Shipyard>(&app, station).modules.len());
    let production = get::<ProductionFacility>(&app, station);
    assert_eq!(
        2,
        production.modules[&REFINED_METALS_PRODUCTION_MODULE_T0_ID.into()].amount
    );
}

fn add_star(sector: &mut IndividualSectorBuilder) {
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
        .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)));
    sector.with_celestial(star);
}

#[test]
fn construction_sites_move_along_with_their_station() {
    let (mut app, station) = create_app_with(vec![], add_star);
    let start = position_of(&app, station);
    run_ticks(&mut app, 100);
    change(&mut app, station, &[(METALS, 2)]);

    for _ in 0..3 {
        run_ticks(&mut app, 100);
        let position = position_of(&app, station);
        assert!(distance(&app, station, start) > 1.0);
        assert_eq!(position, position_of(&app, site(&app, station).unwrap()));
    }
}

/// There's a station in orbit, and a ship which is building something there. It's never done, since there aren't any materials.
fn create_busy_ship() -> (App, Entity, Entity) {
    let (mut app, station) = create_app_with(vec![METALS], add_star);
    let ship = find_by_name(&mut app, "Builder");
    run_until(&mut app, 2000, "the ship to arrive", |app| {
        is_building(app, ship)
    });
    (app, station, ship)
}

fn is_building(app: &App, ship: Entity) -> bool {
    app.world().get::<ShipTask<Construct>>(ship).is_some()
}

#[test]
fn ships_move_along_with_whatever_they_are_building() {
    let (mut app, station, ship) = create_busy_ship();

    let start = position_of(&app, station);
    let offset = |app: &App| {
        position_of(app, ship).local_position - position_of(app, station).local_position
    };
    let expected = offset(&app);
    for _ in 0..10 {
        run_ticks(&mut app, 100);
        assert!(is_building(&app, ship));
        assert!(offset(&app).distance(expected) < 0.1);
    }
    assert!(distance(&app, station, start) > 15.0);

    // It's on its own again as soon as it's done
    let site = site(&app, station).unwrap();
    app.world_mut().entity_mut(site).despawn();
    run_ticks(&mut app, 50);
    assert!(!is_building(&app, ship));
    let position = position_of(&app, ship);
    run_ticks(&mut app, 100);
    assert_eq!(position, position_of(&app, ship));
}

/// The distance to the border depends on the angle, so there's less space on the way from one corner to the next.
#[test]
fn ships_stay_inside_of_the_sector_while_building_something() {
    let (mut app, station, ship) = create_busy_ship();
    let size = get::<Sector>(&app, sector_of(&app, ship)).size;
    let outside = Vec2::new(0.0, 10_000.0);
    let layout = app.world().resource::<MapLayout>();
    let border = layout.closest_position_within_sector(size, outside);
    let mut position = app.world_mut().get_mut::<SectorPosition>(ship).unwrap();
    position.local_position = border;

    // The station moves up at first, and would push the ship over the border
    let start = position_of(&app, station).local_position;
    run_ticks(&mut app, 50);
    assert!(position_of(&app, station).local_position.y > start.y + 1.0);
    let position = position_of(&app, ship).local_position;
    let layout = app.world().resource::<MapLayout>();
    assert!(layout.is_within_sector(size, position));
    assert!(is_building(&app, ship));
    assert!(position.distance(border) < 50.0);
}

#[test]
fn changes_update_the_required_materials() {
    let (mut app, station) = create_app(vec![METALS, SILICA]);
    assert_eq!(100, requested(&app, station, IRON_ORE_ITEM_ID));
    assert_eq!(100, requested(&app, station, CRYSTAL_ORE_ITEM_ID));

    // There's already one of them
    let changes = [(METALS, 1), (SILICA, 2), (SHIPYARD, 1)];
    change(&mut app, station, &changes);
    assert_eq!(vec![SILICA, SILICA, SHIPYARD], build_order(&app, station));
    assert_eq!(200, requested(&app, station, IRON_ORE_ITEM_ID));
    assert_eq!(300, requested(&app, station, CRYSTAL_ORE_ITEM_ID));

    // Whatever has already been delivered isn't needed anymore
    let construction_site = site(&app, station).unwrap();
    give(&mut app, construction_site, CRYSTAL_ORE_ITEM_ID, 30);
    change_with_order(&mut app, station, &[], &[SHIPYARD]);
    assert_eq!(vec![SHIPYARD, SILICA, SILICA], build_order(&app, station));
    assert_eq!(270, requested(&app, station, CRYSTAL_ORE_ITEM_ID));
}

#[test]
fn started_modules_can_be_built_later() {
    let (mut app, station) = create_app(vec![METALS, SILICA]);
    let construction_site = site(&app, station).unwrap();
    give(&mut app, construction_site, IRON_ORE_ITEM_ID, 20);
    run_until(&mut app, 2000, "some materials to be used", |app| {
        stored(app, construction_site, IRON_ORE_ITEM_ID) == 0
    });
    let requested_before = requested(&app, station, IRON_ORE_ITEM_ID);
    assert_eq!(80, requested_before);

    // They remember what they've already got while something else is built
    let started = queued_modules(&app, station)[0];
    assert!(started.progress > 0.0);
    change_with_order(&mut app, station, &[], &[SILICA, METALS]);
    assert_eq!(vec![SILICA, METALS], build_order(&app, station));
    assert_eq!(requested_before, requested(&app, station, IRON_ORE_ITEM_ID));
    give(&mut app, construction_site, CRYSTAL_ORE_ITEM_ID, 100);
    run_until(&mut app, 5000, "the other one to be built", |app| {
        build_order(app, station) == [METALS]
    });
    let continued = queued_modules(&app, station)[0];
    assert_eq!(started.id, continued.id);
    assert_eq!(started.next_step, continued.next_step);
    assert!(continued.progress >= started.progress);
    assert_eq!(requested_before, requested(&app, station, IRON_ORE_ITEM_ID));

    // Somebody has changed their mind, so whatever it was made of is lost
    let stored_before = stored(&app, station, IRON_ORE_ITEM_ID);
    app.world_mut().write_message(ChangeModulesCommand {
        station: station.into(),
        changes: ModuleChanges {
            amounts: [(METALS, 2)].into(),
            build_order: Vec::new(),
            cancelled: [started.id].into(),
        },
    });
    run_ticks(&mut app, 1);
    let remaining = queued_modules(&app, station);
    assert_eq!(1, remaining.len());
    assert_ne!(started.id, remaining[0].id);
    assert!(!remaining[0].is_started());
    assert_eq!(100, requested(&app, station, IRON_ORE_ITEM_ID));

    change(&mut app, station, &[(METALS, 1)]);
    assert_eq!(None, site(&app, station));
    assert_eq!(stored_before, stored(&app, station, IRON_ORE_ITEM_ID));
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

    change(&mut app, station, &[(SILICA, 0)]);

    assert_eq!(None, site(&app, station));
    assert_eq!(0, count::<IsConstructionSite>(&mut app));
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let sites = app.world().get::<SectorContents<ConstructionSite>>(sector);
    assert!(sites.is_none());
    assert_eq!(9, stored(&app, station, CRYSTAL_ORE_ITEM_ID));
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, builder));

    // Starting over should work just fine
    change(&mut app, station, &[(SILICA, 1)]);
    assert_eq!(vec![SILICA], build_order(&app, station));
}

/// There's nothing to do, so there shouldn't be an empty construction site.
#[test]
fn changes_without_any_effect_do_not_create_construction_sites() {
    let (mut app, station) = create_app(vec![SILICA]);
    change(&mut app, station, &[(SILICA, 0)]);
    assert_eq!(None, site(&app, station));

    change_with_order(&mut app, station, &[(METALS, 1)], &[SHIPYARD]);
    assert_eq!(None, site(&app, station));
}

fn amount_of(app: &App, station: Entity, module: ProductionModuleId) -> u32 {
    let production = app.world().get::<ProductionFacility>(station);
    let module = production.and_then(|x| x.modules.get(&ProducerId::from(module)));
    module.map_or(0, |x| x.amount)
}

/// Players only know what the station looked like a moment ago.
#[test]
fn it_does_not_matter_if_modules_are_finished_before_the_changes_arrive() {
    let (mut app, station) = create_app(vec![METALS, METALS, SILICA]);
    let construction_site = site(&app, station).unwrap();
    give(&mut app, construction_site, IRON_ORE_ITEM_ID, 100);
    run_until(&mut app, 5000, "the first module to be built", |app| {
        build_order(app, station).len() == 2
    });

    // There was one of them at the start
    change(&mut app, station, &[(METALS, 4)]);
    assert_eq!(vec![METALS, SILICA, METALS], build_order(&app, station));
    let ids: Vec<_> = queued_modules(&app, station).iter().map(|x| x.id).collect();

    change(&mut app, station, &[(METALS, 3)]);
    let remaining: Vec<_> = queued_modules(&app, station).iter().map(|x| x.id).collect();
    assert_eq!(ids[..2], remaining);
}

#[test]
fn old_modules_are_replaced_once_the_new_ones_are_done() {
    let (mut app, station) = create_app(vec![]);
    let better_metals_id = ProductionModuleId::from_name("refined_metals_production_module_t1");
    let better_metals = ConstructableModuleId::ProductionModule(better_metals_id);
    let old = |app: &App| amount_of(app, station, REFINED_METALS_PRODUCTION_MODULE_T0_ID);
    let new = |app: &App| amount_of(app, station, better_metals_id);

    let changes = [(METALS, 0), (better_metals, 2), (SILICA, 1)];
    change(&mut app, station, &changes);
    let construction_site = site(&app, station).unwrap();
    let replaced = |app: &App| {
        let site = get::<ConstructionSite>(app, construction_site);
        site.replaced_modules.clone()
    };
    assert_eq!(
        [(METALS, 1)],
        replaced(&app).into_iter().collect::<Vec<_>>()[..]
    );

    let orders = get::<BuyOrders>(&app, construction_site).orders().iter();
    let materials: Vec<_> = orders.map(|(item, order)| (*item, order.amount)).collect();
    for (item, amount) in materials {
        give(&mut app, construction_site, item, amount);
    }
    let order = [better_metals, better_metals];
    change_with_order(&mut app, station, &[], &order);
    run_until(&mut app, 10000, "the first one to be built", |app| {
        new(app) == 1
    });
    assert_eq!(1, old(&app));

    // There's never a moment in between, or somebody would save the game right there
    run_until(&mut app, 10000, "the second one to be built", |app| {
        new(app) == 2
    });
    assert_eq!(0, old(&app));
    assert_eq!(vec![SILICA], build_order(&app, station));
    assert!(replaced(&app).is_empty());
}

#[test]
fn old_modules_are_torn_down_right_away_if_nothing_replaces_them() {
    let old = |app: &App, station| amount_of(app, station, REFINED_METALS_PRODUCTION_MODULE_T0_ID);
    let (mut app, station) = create_app(vec![]);
    change(&mut app, station, &[(METALS, 0), (SILICA, 1)]);
    assert_eq!(0, old(&app, station));
    assert_eq!(vec![SILICA], build_order(&app, station));

    // It's the last one of them, but there's going to be another
    let better_storage =
        ConstructableModuleId::StorageModule(StorageModuleId::from_name("storage_module_t1"));
    change(&mut app, station, &[(STORAGE, 0), (better_storage, 1)]);
    let capacity = get::<Inventory>(&app, station).capacity();
    assert!(capacity > 0);

    // Somebody changed their mind, so nobody has to wait for it anymore. But one of them has to stay
    change(&mut app, station, &[(better_storage, 0)]);
    assert_eq!(capacity / 2, get::<Inventory>(&app, station).capacity());
}

/// Delivers all materials and waits until there's nothing left to do.
fn build(app: &mut App, station: Entity) {
    let construction_site = site(app, station).unwrap();
    for item in [IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID] {
        let amount = requested(app, station, item);
        give(app, construction_site, item, amount);
    }
    run_until(app, 5000, "everything to be built", |app| {
        site(app, station).is_none()
    });
}

#[test]
fn storage_modules_make_room_for_more_items() {
    let (mut app, station) = create_app(vec![STORAGE, STORAGE]);
    let capacity = |app: &App| get::<Inventory>(app, station).capacity();
    let ore = |app: &App| get::<BuyOrders>(app, station).orders()[&IRON_ORE_ITEM_ID].buy_up_to;
    let capacity_before = capacity(&app);
    let ore_before = ore(&app);

    build(&mut app, station);

    assert_eq!(
        capacity_before * 2,
        capacity(&app),
        "There were already two of them"
    );
    assert!(
        ore(&app) >= ore_before * 2,
        "The workers don't need any more supplies than before, so there's even a bit more space"
    );
}

/// Players know best how much they want to buy, but they'd still expect to have more space afterwards.
#[test]
fn storage_modules_do_not_change_manual_orders() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(100.0, 50.0), "Station", faction)
        .with_basic_modules()
        .with_buys(vec![IRON_ORE_ITEM_ID])
        .with_sells(vec![CRYSTAL_ORE_ITEM_ID])
        .with_construction_site(vec![STORAGE, STORAGE]);
    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );
    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");

    let limit = |app: &App| {
        let inventory = get::<Inventory>(app, station);
        inventory.get(&IRON_ORE_ITEM_ID).unwrap().storage_limit
    };
    let buy_up_to =
        |app: &App| get::<BuyOrders>(app, station).orders()[&IRON_ORE_ITEM_ID].buy_up_to;
    let selling_for =
        |app: &App| get::<SellOrders>(app, station).orders()[&CRYSTAL_ORE_ITEM_ID].price;
    let (limit_before, buy_up_to_before) = (limit(&app).unwrap(), buy_up_to(&app));
    let price_before = selling_for(&app);

    build(&mut app, station);

    assert_eq!(Some(limit_before * 2), limit(&app));
    assert_eq!(buy_up_to_before, buy_up_to(&app));
    assert!(
        selling_for(&app) > price_before,
        "The same amount takes up a smaller part of the storage, so it's worth more"
    );
}

#[test]
fn defense_modules_come_with_turrets() {
    let module = DefenseModuleId::from_name("beam_defense_module_t1");
    let (mut app, station) = create_app(vec![ConstructableModuleId::DefenseModule(module)]);
    assert!(app.world().get::<Guns>(station).is_none());
    let construction_site = site(&app, station).unwrap();
    let materials = get::<BuyOrders>(&app, construction_site).orders();
    let materials: Vec<_> = materials.iter().map(|(x, y)| (*x, y.amount)).collect();
    for (item, amount) in materials {
        give(&mut app, construction_site, item, amount);
    }
    run_until(&mut app, 5_000, "everything to be built", |app| {
        site(app, station).is_none()
    });
    assert_eq!(9, get::<Guns>(&app, station).iter().count());
}

#[test]
fn docking_modules_let_waiting_ships_in() {
    const SHIPS: usize = 30;
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(100.0, 50.0), "Station", faction)
        .with_basic_modules()
        .with_buys(vec![SILICA_ITEM_ID])
        .with_sells(vec![IRON_ORE_ITEM_ID])
        .with_construction_site(vec![DOCKING]);
    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );
    for i in 0..SHIPS {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(80.0, i as f32),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }
    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    let bay = |app: &App| {
        let bay = get::<DockingBay>(app, station);
        (bay.docked().len(), bay.dock_queue().count())
    };

    // They all want to buy something, and nobody has a reason to leave afterwards.
    for i in 0..SHIPS {
        let ship = find_by_name(&mut app, &format!("Ship {i}"));
        command(
            &mut app,
            ship,
            ExchangeWares::new(
                TypedEntity::Station(station.into()),
                ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 1),
            ),
            TaskInsertionMode::Append,
        );
    }
    let capacity = get::<DockingBay>(&app, station).capacity as usize;
    let slots = get::<DockingBay>(&app, station).simultaneous_inbound_and_outbound_capacity;
    assert!(capacity < SHIPS);
    run_until(&mut app, 5000, "the station to be full", |app| {
        bay(app) == (capacity, SHIPS - capacity)
    });

    build(&mut app, station);
    run_until(&mut app, 1000, "everyone to dock", |app| {
        bay(app) == (SHIPS, 0)
    });
    assert_eq!(SHIPS, count::<bevy::prelude::With<IsDocked>>(&mut app));
    assert_eq!(
        0,
        count::<bevy::prelude::With<ShipTask<AwaitingSignal>>>(&mut app)
    );
    let bay = get::<DockingBay>(&app, station);
    assert!(bay.simultaneous_inbound_and_outbound_capacity > slots);
}

#[test]
fn stations_without_docking_modules_cannot_be_docked_at() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(100.0, 50.0), "Station", faction)
        .with_storage(1, STORAGE_MODULE_T0_ID)
        .with_sells(vec![IRON_ORE_ITEM_ID])
        .with_construction_site(vec![DOCKING]);
    universe
        .stations
        .add(left(-100.0, 50.0), "Buyer", faction)
        .with_basic_modules()
        .with_buys(vec![IRON_ORE_ITEM_ID]);
    for (config, name, behavior) in [
        (
            MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
            "Builder",
            ShipBehaviorSaveData::AutoConstruct,
        ),
        (
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            "Trader",
            ShipBehaviorSaveData::AutoTrade,
        ),
        (
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            "Idler",
            ShipBehaviorSaveData::HoldPosition,
        ),
    ] {
        universe.add_ship(config, left(0.0, 0.0), name, behavior);
    }
    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    let trader = find_by_name(&mut app, "Trader");
    let idler = find_by_name(&mut app, "Idler");
    assert!(app.world().get::<DockingBay>(station).is_none());

    // The station has got some iron to offer, but neither behaviors nor players are able to buy it
    let buy_iron = |app: &mut App| {
        command(
            app,
            idler,
            ExchangeWares::new(
                TypedEntity::Station(station.into()),
                ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 1),
            ),
            TaskInsertionMode::Append,
        );
        run_ticks(app, 1);
    };
    assert!(get::<SellOrders>(&app, station).orders()[&IRON_ORE_ITEM_ID].amount > 0);
    buy_iron(&mut app);
    run_ticks(&mut app, 50);
    assert!(is_idle(&app, idler));
    assert!(is_idle(&app, trader));
    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));

    build(&mut app, station);
    run_ticks(&mut app, 1);
    buy_iron(&mut app);
    assert!(!is_idle(&app, idler));
    run_until(&mut app, 100, "the trader to notice", |app| {
        !is_idle(app, trader)
    });
}

/// Nobody would be able to produce anything without storage, so there wouldn't be a way to get started otherwise.
#[test]
fn essential_modules_only_require_raw_materials() {
    let (mut app, station) = create_app(vec![]);
    change(&mut app, station, &[(STORAGE, 3), (DOCKING, 3)]);
    let site = site(&app, station).unwrap();
    let mut items: Vec<_> = get::<BuyOrders>(&app, site)
        .orders()
        .keys()
        .copied()
        .collect();
    items.sort();
    let mut expected = vec![IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID];
    expected.sort();
    assert_eq!(expected, items);
}

/// A nearly empty ship is never as profitable as a full one, but nothing gets finished without the last materials.
#[test]
fn the_last_materials_are_worth_the_way() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(0.0, 150.0), "Station", faction)
        .with_basic_modules()
        .with_construction_site(vec![SHIPYARD]);
    universe
        .stations
        .add(left(-150.0, 0.0), "Seller", faction)
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID])
        .inventory = Some(InventorySaveData {
        items: vec![(IRON_ORE_ITEM_ID, 1000)],
    });
    // There's always something to do for the only trader
    universe
        .stations
        .add(left(0.0, -150.0), "Buyer", faction)
        .with_storage(10, STORAGE_MODULE_T0_ID)
        .with_docking(1, DOCKING_MODULE_T0_ID)
        .with_buys(vec![IRON_ORE_ITEM_ID])
        .inventory = Some(InventorySaveData::default());
    universe.ships.add(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        0.0,
        "Trader",
        ShipBehaviorSaveData::AutoTrade,
        faction,
    );

    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    let site = site(&app, station).unwrap();
    let required = get::<BuyOrders>(&app, site).orders()[&IRON_ORE_ITEM_ID].buy_up_to;
    // The first delivery is already on its way
    let missing = requested(&app, station, IRON_ORE_ITEM_ID);
    give(&mut app, site, IRON_ORE_ITEM_ID, missing - 1);
    run_ticks(&mut app, 600);
    assert_eq!(required, stored(&app, site, IRON_ORE_ITEM_ID));
}
