//! Goods must never appear out of nowhere or vanish, no matter what ships are doing.

mod helpers;

use bevy::prelude::{App, Entity, Vec2};
use common::components::production_facility::ProductionFacility;
use common::components::task_queue::TaskQueue;
use common::events::task_events::TaskInsertionMode;
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::simulation_transform::SimulationTransform;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToPosition;
use game_data::{
    IRON_ORE_ITEM_ID, ItemId, REFINED_METALS_ITEM_ID, REFINED_METALS_PRODUCTION_MODULE_ID,
    REFINED_METALS_RECIPE_ID,
};
use helpers::*;
use persistence::data::ShipBehaviorSaveData;
use ship_ai::{TaskCancellationWhileActiveRequest, TaskCancellationWhileInQueueRequest};

const SHIP_COUNT: usize = 8;

/// A mine sells ore to a forge in another sector, which sells metals to a consumer in the first sector.
fn create_economy() -> App {
    let mut universe = TestUniverse::default();
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    universe.gates.add(
        LocalHexPosition::new(LEFT_SECTOR, Vec2::new(250.0, 0.0)),
        LocalHexPosition::new(RIGHT_SECTOR, Vec2::new(-250.0, 0.0)),
    );

    let faction = PersistentFactionId::next();
    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, 150.0)),
            "Mine",
            faction,
        )
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    universe
        .stations
        .add(
            LocalHexPosition::new(RIGHT_SECTOR, Vec2::new(0.0, 150.0)),
            "Forge",
            faction,
        )
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_ID,
            REFINED_METALS_RECIPE_ID,
        )
        .with_buys(vec![IRON_ORE_ITEM_ID])
        .with_sells(vec![REFINED_METALS_ITEM_ID]);
    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, -150.0)),
            "Consumer",
            faction,
        )
        .with_buys(vec![REFINED_METALS_ITEM_ID]);

    for i in 0..SHIP_COUNT {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(i as f32 * 10.0, 0.0)),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::AutoTrade,
        );
    }

    universe.build()
}

/// Every production run turns 5 ore into 13 metals, so this has to remain constant.
fn total_iron_value(app: &mut App) -> u32 {
    const ORE_PER_RUN: u32 = 5;
    const METALS_PER_RUN: u32 = 13;

    let running_recipes: usize = app
        .world_mut()
        .query::<&ProductionFacility>()
        .iter(app.world())
        .flat_map(|x| x.modules.values())
        .map(|x| x.running_recipes.len())
        .sum();

    total_stored(app, IRON_ORE_ITEM_ID) * METALS_PER_RUN
        + total_stored(app, REFINED_METALS_ITEM_ID) * ORE_PER_RUN
        + running_recipes as u32 * ORE_PER_RUN * METALS_PER_RUN
}

fn ships(app: &mut App) -> Vec<Entity> {
    (0..SHIP_COUNT)
        .map(|i| find_by_name(app, &format!("Ship {i}")))
        .collect()
}

#[test]
fn goods_are_neither_created_nor_lost() {
    let mut app = create_economy();
    let consumer = find_by_name(&mut app, "Consumer");
    let expected = total_iron_value(&mut app);
    let consumer_stock_before = stored(&app, consumer, REFINED_METALS_ITEM_ID);

    for _ in 0..100 {
        run_ticks(&mut app, 100);
        assert_eq!(expected, total_iron_value(&mut app));
    }

    assert!(
        stored(&app, consumer, REFINED_METALS_ITEM_ID) > consumer_stock_before,
        "Ships should have delivered something to the consumer"
    );
}

/// Interrupts ships at all sorts of inconvenient moments, and verifies that everything is cleaned up properly afterwards.
#[test]
fn interrupting_ships_neither_loses_goods_nor_leaks_reservations() {
    let mut app = create_economy();
    let ships = ships(&mut app);
    let expected = total_iron_value(&mut app);

    for i in 0..400 {
        let ship = ships[i % SHIP_COUNT];
        match i % 3 {
            0 => {
                app.world_mut()
                    .write_message(TaskCancellationWhileActiveRequest {
                        entity: ship.into(),
                    });
            }
            1 => {
                app.world_mut()
                    .write_message(TaskCancellationWhileInQueueRequest {
                        entity: ship.into(),
                        task_position_in_queue: i % 7,
                    });
            }
            _ => {
                let sector = common::types::entity_wrappers::SectorEntity::from(find_sector(
                    &mut app,
                    i % 2,
                ));
                let position = sector_position(&app, sector.into(), Vec2::new(-100.0, 20.0));
                command(&mut app, ship, position, TaskInsertionMode::Prepend);
            }
        }

        run_ticks(&mut app, 11);
        assert_eq!(expected, total_iron_value(&mut app), "after step {i}");
    }

    // Once nobody is trading anymore, all reservations need to be gone.
    for ship in &ships {
        app.world_mut()
            .entity_mut(*ship)
            .remove::<common::components::ship_behavior::ShipBehavior<
                common::types::ship_behaviors::AutoTradeBehavior,
            >>();
    }
    let all_ships = ships.clone();
    run_until(&mut app, 5000, "all ships to be idle", move |app| {
        all_ships.iter().all(|x| is_idle(app, *x))
    });

    assert_eq!(0, total_planned_by_ships(&app, &ships, IRON_ORE_ITEM_ID));
    assert_eq!(
        0,
        total_planned_by_ships(&app, &ships, REFINED_METALS_ITEM_ID)
    );
    assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
    assert_eq!(expected, total_iron_value(&mut app));

    // No docking slots may be blocked by ships which aren't there.
    let docked_ships: usize = ["Mine", "Forge", "Consumer"]
        .map(|x| find_by_name(&mut app, x))
        .iter()
        .map(|x| {
            get::<common::components::DockingBay>(&app, *x)
                .docked()
                .len()
        })
        .sum();
    let ships_which_are_docked = ships
        .iter()
        .filter(|x| {
            app.world()
                .get::<common::components::IsDocked>(**x)
                .is_some()
        })
        .count();
    assert_eq!(ships_which_are_docked, docked_ships);
    for ship in ships {
        assert!(get::<TaskQueue>(&app, ship).queue.is_empty());
    }
}

fn total_planned_by_ships(app: &App, ships: &[Entity], item: ItemId) -> u32 {
    ships
        .iter()
        .filter_map(|x| get::<economy::Inventory>(app, *x).get(&item))
        .map(|x| x.planned_incoming + x.planned_selling)
        .sum()
}

fn find_sector(app: &mut App, index: usize) -> Entity {
    let coordinate = [LEFT_SECTOR, RIGHT_SECTOR][index];
    app.world_mut()
        .query::<(Entity, &common::components::Sector)>()
        .iter(app.world())
        .find(|(_, x)| x.coordinate == coordinate)
        .unwrap()
        .0
}

fn sector_position(app: &App, sector: Entity, local_position: Vec2) -> MoveToPosition {
    MoveToPosition {
        sector_position: SectorPosition {
            sector: sector.into(),
            local_position,
        },
        global_position: get::<common::components::Sector>(app, sector).world_pos + local_position,
    }
}

/// The outcome of a tick may never depend on thread timings, as multiplayer would be impossible otherwise.
#[test]
fn simulation_is_deterministic() {
    fn simulate() -> Vec<(Vec2, u32, u32)> {
        let mut app = create_economy();
        run_ticks(&mut app, 1500);
        ships(&mut app)
            .into_iter()
            .map(|x| {
                (
                    get::<SimulationTransform>(&app, x).translation,
                    stored(&app, x, IRON_ORE_ITEM_ID),
                    stored(&app, x, REFINED_METALS_ITEM_ID),
                )
            })
            .collect()
    }

    // Running them at the same time makes it more likely to end up with different timings.
    let simulations = [(); 3].map(|_| std::thread::spawn(simulate));
    let [first, second, third] = simulations.map(|x| x.join().unwrap());
    assert_eq!(first, second);
    assert_eq!(first, third);
}

/// If this fails, there's a new system which isn't part of an ordered [common::system_sets::SimulationSystems] set.
#[test]
fn all_simulation_systems_have_an_explicit_order() {
    let expected = simulation_system_order(None);
    assert!(expected.len() > 50);

    // Systems without an explicit order are shuffled, so they would end up somewhere else.
    for seed in 0..5 {
        assert_eq!(expected, simulation_system_order(Some(seed)));
    }
}
