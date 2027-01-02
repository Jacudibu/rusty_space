//! Tests for the lifecycle of individual ship tasks inside a running simulation.

mod helpers;

use bevy::prelude::{App, Entity, Vec2, With};
use common::commands::DestroyShipCommand;
use common::commands::TaskInsertionMode;
use common::components::celestials::GasGiant;
use common::components::interaction_queue::{InteractionQueue, InteractionQueueResult};
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{
    Asteroid, ConstructionSite, DockingBay, InSector, IsDocked, Rotation, Sector, SectorContents,
    Ship, SimulationScale, Station,
};
use common::constants;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_wrappers::TypedEntity;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::types::ship_tasks::{
    Construct, DockAtEntity, ExchangeWares, HarvestGas, MineAsteroid, MoveToSector,
};
use economy::ExchangeWareData;
use economy::{BuyOrders, TradeOrder};
use game_data::{
    CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID, ProducerId,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, WAFERS_PRODUCTION_MODULE_T0_ID,
};
use helpers::*;
use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
use rstest::rstest;
use ship_ai::CancelTaskCommand;
use test_utils::test_app::TestApp;
use universe_builder::celestial_builder::SectorCelestialBuilder;

/// Two connected sectors, with a station inside each of them.
fn create_universe(ship_config: ShipConfigId, ships: usize) -> TestApp {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    universe
        .gate_pairs
        .add(left(250.0, 0.0), right(-250.0, 0.0));

    let faction = PersistentFactionId::next();
    universe
        .stations
        .add(left(0.0, 150.0), "Seller", faction)
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    universe
        .stations
        .add(right(0.0, 150.0), "Buyer", faction)
        .with_basic_modules()
        .with_buys(vec![IRON_ORE_ITEM_ID]);

    for i in 0..ships {
        universe.add_ship(
            ship_config,
            left(i as f32, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }

    universe
}

fn order_trade_run(app: &mut App, ship: Entity, amount: u32) {
    let seller = find_by_name(app, "Seller");
    let buyer = find_by_name(app, "Buyer");
    command(
        app,
        ship,
        ExchangeWares::new(
            TypedEntity::AnyWithInventory(seller),
            ExchangeWareData::Buy(IRON_ORE_ITEM_ID, amount),
        ),
        TaskInsertionMode::Append,
    );
    command(
        app,
        ship,
        ExchangeWares::new(
            TypedEntity::AnyWithInventory(buyer),
            ExchangeWareData::Sell(IRON_ORE_ITEM_ID, amount),
        ),
        TaskInsertionMode::Append,
    );
}

fn cancel_task(app: &mut App, ship: Entity, position: usize) {
    let task = task_id(app, ship, position).unwrap();
    app.world_mut().write_message(CancelTaskCommand {
        entity: ship.into(),
        task,
    });
}

#[test]
fn queued_tasks_only_dock_once() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");
    let seller = find_by_name(&mut app, "Seller");

    for _ in 0..2 {
        command(
            &mut app,
            ship,
            ExchangeWares::new(
                TypedEntity::AnyWithInventory(seller),
                ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 10),
            ),
            TaskInsertionMode::Append,
        );
    }
    run_ticks(&mut app, 2);

    let docking_tasks = get::<TaskQueue>(&app, ship)
        .kinds()
        .filter(|x| matches!(x, TaskKind::DockAtEntity { .. }))
        .count();
    assert_eq!(1, docking_tasks);

    run_until(&mut app, 1000, "both trades to finish", |app| {
        is_idle(app, ship)
    });
    assert_eq!(20, stored(&app, ship, IRON_ORE_ITEM_ID));
}

#[test]
fn cancelling_a_queued_trade_releases_the_goods() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");

    order_trade_run(&mut app, ship, 20);
    run_ticks(&mut app, 2);
    assert!(total_planned(&mut app, IRON_ORE_ITEM_ID) > 0);

    cancel_task(&mut app, ship, 1);
    run_ticks(&mut app, 2);

    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
}

#[test]
fn cancelling_the_active_task_stops_the_ship() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");
    let sector = sector_of(&app, ship);

    let task = move_to(sector, Vec2::new(0.0, -400.0));
    command(&mut app, ship, task, TaskInsertionMode::Append);
    run_ticks(&mut app, 50);
    cancel_task(&mut app, ship, 0);
    run_ticks(&mut app, 100);
    assert!(is_idle(&app, ship));

    let position = position_of(&app, ship);
    run_ticks(&mut app, 50);
    assert!(distance(&app, ship, position) < 1.0);
}

/// That's what happens when using ctrl + right click on a ship that's busy.
#[test]
fn ships_continue_what_they_were_doing_after_an_interruption() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");
    let buyer = find_by_name(&mut app, "Buyer");
    let sector = sector_of(&app, ship);
    let stock_before = stored(&app, buyer, IRON_ORE_ITEM_ID);

    order_trade_run(&mut app, ship, 20);
    run_ticks(&mut app, 10);

    let detour = move_to(sector, Vec2::new(0.0, -300.0));
    let detour_position = detour.sector_position;
    command(&mut app, ship, detour, TaskInsertionMode::Prepend);

    run_until(&mut app, 1000, "the ship to take a detour", |app| {
        distance(app, ship, detour_position) < 20.0
    });
    run_until(&mut app, 3000, "the trade run to be completed", |app| {
        is_idle(app, ship)
    });

    assert_eq!(stock_before + 20, stored(&app, buyer, IRON_ORE_ITEM_ID));
    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
}

#[test]
fn interrupted_ships_find_their_way_back_from_other_sectors() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");
    let buyer = find_by_name(&mut app, "Buyer");
    let left_sector = sector_of(&app, ship);
    let right_sector = sector_of(&app, buyer);

    let target = move_to(left_sector, Vec2::new(0.0, -300.0));
    let target_position = target.sector_position;
    command(&mut app, ship, target, TaskInsertionMode::Append);
    run_ticks(&mut app, 10);

    let detour = move_to(right_sector, Vec2::ZERO);
    command(&mut app, ship, detour, TaskInsertionMode::Prepend);
    run_until(
        &mut app,
        3000,
        "the ship to go to the other sector",
        |app| {
            app.world()
                .get::<InSector<Ship>>(ship)
                .is_some_and(|x| Entity::from(x.sector()) == right_sector)
        },
    );
    run_until(&mut app, 3000, "the ship to be done", |app| {
        is_idle(app, ship)
    });

    assert_eq!(left_sector, sector_of(&app, ship));
    assert!(distance(&app, ship, target_position) < 20.0);
}

#[test]
fn destroyed_stations_do_not_confuse_ships() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 2).build();
    let docked_ship = find_by_name(&mut app, "Ship 0");
    let approaching_ship = find_by_name(&mut app, "Ship 1");
    let seller = find_by_name(&mut app, "Seller");

    let dock = DockAtEntity {
        target: TypedEntity::Station(seller.into()),
    };
    command(&mut app, docked_ship, dock, TaskInsertionMode::Append);
    run_until(&mut app, 1000, "the ship to dock", |app| {
        app.world().get::<IsDocked>(docked_ship).is_some()
    });

    order_trade_run(&mut app, approaching_ship, 20);
    run_ticks(&mut app, 5);
    app.world_mut().entity_mut(seller).despawn();

    let sector = sector_of(&app, docked_ship);
    let target = move_to(sector, Vec2::new(0.0, -200.0));
    command(&mut app, docked_ship, target, TaskInsertionMode::Append);
    run_until(&mut app, 1000, "both ships to be done", |app| {
        is_idle(app, docked_ship) && is_idle(app, approaching_ship)
    });

    assert!(app.world().get::<IsDocked>(docked_ship).is_none());
    assert_eq!(1.0, get::<SimulationScale>(&app, docked_ship).scale);
    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
}

fn create_asteroid_universe(ore: u32, ships: usize) -> App {
    let mut universe = create_test_app();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_asteroids(stationary_iron_asteroid(ore, Vec2::new(0.0, 50.0)));

    for i in 0..ships {
        universe.add_ship(
            MOCK_MINING_SHIP_CONFIG_ID,
            left(0.0, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }

    let mut app = universe.build();
    let asteroid = single::<Asteroid>(&mut app);
    for i in 0..ships {
        let ship = find_by_name(&mut app, &format!("Ship {i}"));
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 500);
        command(
            &mut app,
            ship,
            MineAsteroid::new(asteroid.into()),
            TaskInsertionMode::Append,
        );
    }
    app
}

#[test]
fn mining_yields_ore_once_per_second() {
    let mut app = create_asteroid_universe(10_000, 1);
    let ship = find_by_name(&mut app, "Ship 0");
    let amount_per_second = get::<common::components::AsteroidMiner>(&app, ship).amount_per_second;

    run_until(&mut app, 500, "the first ore", |app| {
        stored(app, ship, IRON_ORE_ITEM_ID) > 0
    });
    assert_eq!(amount_per_second, stored(&app, ship, IRON_ORE_ITEM_ID));

    run_ticks(&mut app, 30);
    assert_eq!(amount_per_second * 4, stored(&app, ship, IRON_ORE_ITEM_ID));
}

#[test]
fn ships_sharing_an_asteroid_only_receive_the_ore_it_contains() {
    let mut app = create_asteroid_universe(47, 3);

    run_until(&mut app, 500, "all ships to be done", |app| {
        total_stored(app, IRON_ORE_ITEM_ID) >= 47
    });
    run_ticks(&mut app, 30);

    assert_eq!(47, total_stored(&mut app, IRON_ORE_ITEM_ID));
    assert_eq!(0, count::<With<Asteroid>>(&mut app));
}

/// How long these take doesn't matter: there's more than enough to harvest and mine, and nobody else is going to make room.
#[rstest]
#[case::harvesting(MOCK_HARVESTING_SHIP_CONFIG_ID, false)]
#[case::waiting_to_harvest(MOCK_HARVESTING_SHIP_CONFIG_ID, true)]
#[case::mining(MOCK_MINING_SHIP_CONFIG_ID, false)]
#[case::waiting_to_dock(MOCK_TRANSPORT_SHIP_CONFIG_ID, true)]
fn ships_stay_next_to_targets_in_orbit(#[case] config: ShipConfigId, #[case] has_to_wait: bool) {
    let mut universe = create_test_app();
    let create = |kind, x| SectorCelestialBuilder::new(kind, Vec2::new(x, 0.0));
    let sun = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
    let resources = vec![HYDROGEN_ITEM_ID];
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_celestial(create(CelestialKindSaveData::Star, 0.0).with_mass(sun))
        .with_celestial(create(CelestialKindSaveData::GasGiant { resources }, 130.0))
        .with_asteroid_belt(iron_asteroid_belt(260.0, &[10_000]));
    universe
        .stations
        .add(left(-130.0, 0.0), "Station", PersistentFactionId::next())
        .with_basic_modules();
    universe.add_ship(
        config,
        left(0.0, 130.0),
        "Ship",
        ShipBehaviorSaveData::HoldPosition,
    );

    let mut app = universe.build();
    let ship = find_by_name(&mut app, "Ship");
    let (target, task): (_, TaskKind) = if config == MOCK_HARVESTING_SHIP_CONFIG_ID {
        let planet = single::<GasGiant>(&mut app);
        set_storage_space(&mut app, ship, HYDROGEN_ITEM_ID, 1_000_000);
        let task = HarvestGas::new(planet.into(), HYDROGEN_ITEM_ID);
        (planet, task.into())
    } else if config == MOCK_MINING_SHIP_CONFIG_ID {
        let asteroid = single::<Asteroid>(&mut app);
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 1_000_000);
        (asteroid, MineAsteroid::new(asteroid.into()).into())
    } else {
        let station = find_by_name(&mut app, "Station");
        let target = TypedEntity::Station(station.into());
        (station, DockAtEntity { target }.into())
    };
    if has_to_wait {
        let nobody = (DockingBay::new(0, 0), InteractionQueue::new(0));
        app.world_mut().entity_mut(target).insert(nobody);
    }
    command(&mut app, ship, task, TaskInsertionMode::Append);

    let has_arrived = |app: &App| match active_task(app, ship) {
        Some(TaskKind::AwaitingSignal { .. }) => has_to_wait,
        Some(TaskKind::HarvestGas { .. } | TaskKind::MineAsteroid { .. }) => !has_to_wait,
        _ => false,
    };
    run_until(&mut app, 3000, "the ship to arrive", |app| has_arrived(app));

    let start = position_of(&app, target);
    let offset =
        |app: &App| position_of(app, ship).local_position - position_of(app, target).local_position;
    let expected = offset(&app);
    for _ in 0..10 {
        run_ticks(&mut app, 100);
        assert!(has_arrived(&app));
        assert!(offset(&app).distance(expected) < 0.1);
    }
    assert!(distance(&app, target, start) > 10.0);
}

#[test]
fn harvesters_make_room_for_the_next_ship() {
    let mut universe = create_test_app();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_celestial(
            SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
        )
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::GasGiant {
                resources: vec![HYDROGEN_ITEM_ID],
            },
            Vec2::new(200.0, 0.0),
        ));
    // More than the amount of ships which may harvest at the same time
    for i in 0..10 {
        universe.add_ship(
            MOCK_HARVESTING_SHIP_CONFIG_ID,
            left(150.0, i as f32 * 10.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }

    let mut app = universe.build();
    let planet = single::<GasGiant>(&mut app);
    let ships: Vec<Entity> = (0..10)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    for ship in &ships {
        set_storage_space(&mut app, *ship, HYDROGEN_ITEM_ID, 500);
        command(
            &mut app,
            *ship,
            HarvestGas::new(planet.into(), HYDROGEN_ITEM_ID),
            TaskInsertionMode::Append,
        );
    }

    run_until(&mut app, 1000, "a ship to wait in line", |app| {
        ships
            .iter()
            .any(|x| matches!(active_task(app, *x), Some(TaskKind::AwaitingSignal { .. })))
    });
    // Cancel one ship that's waiting, and another one that's already harvesting
    let cancelled: Vec<Entity> = [
        ships.iter().find(|x| {
            matches!(
                active_task(&app, **x),
                Some(TaskKind::AwaitingSignal { .. })
            )
        }),
        ships
            .iter()
            .find(|x| matches!(active_task(&app, **x), Some(TaskKind::HarvestGas { .. }))),
    ]
    .into_iter()
    .flatten()
    .copied()
    .collect();
    assert_eq!(2, cancelled.len());
    for ship in &cancelled {
        cancel_task(&mut app, *ship, 0);
    }

    run_until(&mut app, 5000, "all ships to be done", |app| {
        ships.iter().all(|x| is_idle(app, *x))
    });

    let full_ships = ships
        .iter()
        .filter(|x| stored(&app, **x, HYDROGEN_ITEM_ID) > 0)
        .count();
    assert!(
        full_ships >= 8,
        "Only {full_ships} ships were able to harvest"
    );
    assert_eq!(
        0,
        get::<InteractionQueue>(&app, planet).currently_interacting()
    );
}

#[test]
fn construction_sites_build_all_modules_in_order() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(0.0, 100.0), "Station", faction)
        .with_construction_site(vec![
            ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
            ConstructableModuleId::ProductionModule(WAFERS_PRODUCTION_MODULE_T0_ID),
        ]);
    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Builder",
        ShipBehaviorSaveData::HoldPosition,
    );
    let mut app = universe.build();

    let station = single::<Station>(&mut app);
    let site = single::<ConstructionSite>(&mut app);
    let builder = find_by_name(&mut app, "Builder");

    let requested = |app: &App, item| {
        get::<BuyOrders>(app, site)
            .orders()
            .get(&item)
            .map_or(0, |x| x.amount)
    };
    assert_eq!(200, requested(&app, IRON_ORE_ITEM_ID));
    assert_eq!(50, requested(&app, CRYSTAL_ORE_ITEM_ID));

    command(
        &mut app,
        builder,
        Construct {
            target: site.into(),
        },
        TaskInsertionMode::Append,
    );
    give(&mut app, site, IRON_ORE_ITEM_ID, 200);
    give(&mut app, site, CRYSTAL_ORE_ITEM_ID, 50);

    run_until(&mut app, 20_000, "the first module", |app| {
        app.world().get::<ProductionFacility>(station).is_some()
    });
    let modules = &get::<ProductionFacility>(&app, station).modules;
    assert!(modules.contains_key(&ProducerId::from(REFINED_METALS_PRODUCTION_MODULE_T0_ID)));
    assert!(!modules.contains_key(&ProducerId::from(WAFERS_PRODUCTION_MODULE_T0_ID)));
    assert_eq!(100, stored(&app, site, IRON_ORE_ITEM_ID));
    assert_eq!(0, requested(&app, IRON_ORE_ITEM_ID));

    run_until(
        &mut app,
        20_000,
        "the construction site to be done",
        |app| app.world().get_entity(site).is_err(),
    );
    run_ticks(&mut app, 2);

    assert!(
        get::<ProductionFacility>(&app, station)
            .modules
            .contains_key(&ProducerId::from(WAFERS_PRODUCTION_MODULE_T0_ID))
    );
    assert!(get::<Station>(&app, station).construction_site.is_none());
    assert!(is_idle(&app, builder));
}

#[test]
fn docking_bays_are_empty_after_everyone_left() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 30).build();
    let seller = find_by_name(&mut app, "Seller");
    let ships: Vec<Entity> = (0..30)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    let sector = sector_of(&app, ships[0]);

    // There isn't enough space for all of them at once
    for ship in &ships {
        let dock = DockAtEntity {
            target: TypedEntity::Station(seller.into()),
        };
        command(&mut app, *ship, dock, TaskInsertionMode::Append);
        let target = move_to(sector, Vec2::new(0.0, -200.0));
        command(&mut app, *ship, target, TaskInsertionMode::Append);
    }

    run_until(&mut app, 5000, "all ships to be done", |app| {
        ships.iter().all(|x| is_idle(app, *x))
    });
    assert!(get::<DockingBay>(&app, seller).docked().is_empty());
}

/// Ships are destroyed one after another, and all steps of a trade run get interrupted at least once.
#[test]
fn destroyed_ships_do_not_leave_anything_behind() {
    const SHIPS: usize = 120;
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, SHIPS).build();
    let mut ships: Vec<Entity> = (0..SHIPS)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    for ship in &ships {
        order_trade_run(&mut app, *ship, 1);
    }

    let mut interrupted_tasks = std::collections::HashSet::new();
    let mut ticks = 0;
    while !ships.is_empty() {
        run_ticks(&mut app, 1);
        ticks += 1;

        // Some steps only take a single tick, so we need to watch out for them.
        let does_something_new = |ship: &Entity| {
            active_task(&app, *ship)
                .is_some_and(|x| !interrupted_tasks.contains(&std::mem::discriminant(x)))
        };
        let destroyed = match ships.iter().position(does_something_new) {
            Some(index) => ships.remove(index),
            // The first ships are the first ones who get to dock, so they need to survive for a while
            None if ticks % 9 == 0 => ships.pop().unwrap(),
            None => continue,
        };

        if let Some(task) = active_task(&app, destroyed) {
            interrupted_tasks.insert(std::mem::discriminant(task));
        }
        app.world_mut().write_message(DestroyShipCommand {
            ship: destroyed.into(),
        });
    }
    run_ticks(&mut app, 2);

    // Moving, requesting access, waiting for it, docking, exchanging wares, undocking and using a gate
    assert_eq!(7, interrupted_tasks.len());

    assert_eq!(0, count::<IsShip>(&mut app));
    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
    assert_eq!(0, count::<With<SectorContents<Ship>>>(&mut app));
    for mut bay in app
        .world_mut()
        .query::<&mut DockingBay>()
        .iter_mut(app.world_mut())
    {
        assert!(bay.docked().is_empty());
        for i in 0..bay.simultaneous_inbound_and_outbound_capacity {
            let ship = Entity::from_raw_u32(1_000_000 + i).unwrap().into();
            assert_eq!(
                InteractionQueueResult::ProceedImmediately,
                bay.try_dock(ship)
            );
        }
    }
}

/// How close ships are able to get to the border.
fn distance_to_border(app: &App, ship: Entity) -> f32 {
    let map_layout = MapLayout::default();
    let position = position_of(app, ship).local_position;
    let size = get::<Sector>(app, sector_of(app, ship)).size;
    assert!(map_layout.is_within_sector(size, position), "{position}");
    map_layout
        .closest_position_within_sector(size, position)
        .distance(position)
}

fn set_velocity(app: &mut App, ship: Entity, velocity: f32) {
    let mut ship = app.world_mut().entity_mut(ship);
    ship.get_mut::<ShipVelocity>().unwrap().forward = velocity;
}

#[rstest]
#[case::smallest(SectorSize::SMALLEST)]
#[case::normal(SectorSize::NORMAL)]
#[case::largest(SectorSize::LARGEST)]
fn ships_stop_at_the_border_of_their_sector(#[case] size: SectorSize) {
    let mut universe = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 36);
    for sector in universe.sectors.iter_mut() {
        sector.with_size(size);
    }
    let mut app = universe.build();
    let ships: Vec<_> = (0..36)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    let sector = sector_of(&app, ships[0]);
    let start = size.incircle_radius() - 45.0;
    for (i, ship) in ships.iter().enumerate() {
        let mut ship = app.world_mut().entity_mut(*ship);
        let mut rotation = ship.get_mut::<Rotation>().unwrap();
        rotation.rotate((i as f32 * 10.0).to_radians());
        let direction = rotation.forward();
        ship.get_mut::<SectorPosition>().unwrap().local_position = direction * start;
    }

    // That's fast enough to end up far outside before their engines are able to stop them
    for ship in &ships {
        set_velocity(&mut app, *ship, 150.0);
    }
    for _ in 0..100 {
        app.update();
        for ship in &ships {
            let is_at_border = distance_to_border(&app, *ship) < 0.01;
            let velocity = get::<ShipVelocity>(&app, *ship).forward;
            assert!(!is_at_border || velocity == 0.0, "{velocity}");
        }
    }
    for ship in &ships {
        let distance = distance_to_border(&app, *ship);
        assert!(distance < 1.0, "{distance}");
        assert_eq!(0.0, get::<ShipVelocity>(&app, *ship).forward);
    }

    // They are still able to turn around and fly away
    for ship in &ships {
        let task = move_to(sector, Vec2::ZERO);
        command(&mut app, *ship, task, TaskInsertionMode::Append);
    }
    app.update();
    run_until(&mut app, 2000, "everyone to come back", |app| {
        ships.iter().all(|x| is_idle(app, *x))
    });
    for ship in &ships {
        assert!(position_of(&app, *ship).local_position.length() < 10.0);
    }
}

/// Nobody slows down on their way to a gate, so there might not be enough space to stop in front of the border.
#[test]
fn ships_do_not_leave_their_sector_if_they_are_not_allowed_to_use_the_gate() {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    universe
        .gate_pairs
        .add(left(450.0, 0.0), right(-450.0, 0.0));
    universe.add_ship(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Ship",
        ShipBehaviorSaveData::HoldPosition,
    );
    let mut app = universe.build();
    let ship = find_by_name(&mut app, "Ship");

    let task = MoveToSector {
        sector: find_sector(&mut app, RIGHT_SECTOR).into(),
    };
    command(&mut app, ship, task, TaskInsertionMode::Append);
    run_until(&mut app, 1000, "the ship to arrive at the gate", |app| {
        position_of(app, ship).local_position.x > 420.0
    });

    let task = task_id(&app, ship, 0).unwrap();
    app.world_mut().write_message(CancelTaskCommand {
        entity: ship.into(),
        task,
    });
    for _ in 0..100 {
        app.update();
        distance_to_border(&app, ship);
    }
    assert!(is_idle(&app, ship));
    assert!(distance_to_border(&app, ship) < 1.0);
}

/// Everything that's a valid target has to be reachable.
#[test]
fn ships_are_able_to_reach_the_border() {
    let mut app = create_universe(MOCK_TRANSPORT_SHIP_CONFIG_ID, 1).build();
    let ship = find_by_name(&mut app, "Ship 0");
    let sector = sector_of(&app, ship);

    for angle in [0, 30, 75, 90, 180, 200, 270, 310] {
        let direction = Vec2::from_angle((angle as f32).to_radians());
        let far_away = direction * constants::SECTOR_SIZE * 2.0;
        let target =
            MapLayout::default().closest_position_within_sector(SectorSize::NORMAL, far_away);

        let task = move_to(sector, target);
        command(&mut app, ship, task, TaskInsertionMode::Append);
        app.update();
        run_until(&mut app, 1000, "the ship to arrive", |app| {
            distance_to_border(app, ship);
            is_idle(app, ship)
        });
        assert!(position_of(&app, ship).local_position.distance(target) < 10.0);
    }
}
