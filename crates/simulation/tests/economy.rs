//! Goods must never appear out of nowhere or vanish, no matter what ships are doing.

mod helpers;

use bevy::prelude::{App, Entity, Or, Sprite, Transform, Vec2, With};
use common::commands::TaskInsertionMode;
use common::components::ConstructionSite;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::task_queue::TaskQueue;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use economy::{BuyOrders, Inventory, PriceSetting, SellOrders, TradeOrder};
use game_data::{
    CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, DOCKING_MODULE_T0_ID, ENERGY_CELL_ITEM_ID,
    GADGET_ITEM_ID, IRON_ORE_ITEM_ID, ItemId, ItemManifest, MEAL_ITEM_ID, ProductionModuleId,
    REFINED_METALS_ITEM_ID, REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID,
    RecipeId, SHIPYARD_MODULE_T0_ID, SILICA_ITEM_ID, STORAGE_MODULE_T0_ID, TOOL_ITEM_ID,
    WAFER_ITEM_ID,
};
use helpers::*;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use ship_ai::CancelTaskCommand;
use test_utils::test_app::{TestApp, use_mock_ship_templates};

const SHIP_COUNT: usize = 8;

/// Keeps every sector running until the end of the test, nobody needs to deliver any energy cells.
const ENOUGH_ENERGY_CELLS: u32 = 100_000;

/// A mine sells ore to a forge in another sector, which sells metals to a consumer in the first sector.
fn create_economy() -> App {
    create_economy_in(create_test_app())
}

fn create_economy_in(mut universe: TestApp) -> App {
    let faction = PersistentFactionId::next();
    for sector in [LEFT_SECTOR, RIGHT_SECTOR] {
        universe
            .sectors
            .add(sector)
            .with_owner(faction)
            .with_energy_cells(ENOUGH_ENERGY_CELLS);
    }
    universe.gate_pairs.add(
        LocalHexPosition::new(LEFT_SECTOR, Vec2::new(250.0, 0.0)),
        LocalHexPosition::new(RIGHT_SECTOR, Vec2::new(-250.0, 0.0)),
    );

    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, 150.0)),
            "Mine",
            faction,
        )
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    universe
        .stations
        .add(
            LocalHexPosition::new(RIGHT_SECTOR, Vec2::new(0.0, 150.0)),
            "Forge",
            faction,
        )
        .with_basic_modules()
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, -150.0)),
            "Consumer",
            faction,
        )
        .with_basic_modules()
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

/// It takes ages for prices to change in huge stations, so there need to be profitable trades right from the start.
#[test]
fn ships_start_trading_right_away() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, 150.0)),
            "Mine",
            faction,
        )
        .with_storage(1_560, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    universe
        .stations
        .add(
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(0.0, -150.0)),
            "Forge",
            faction,
        )
        .with_storage(1_560, STORAGE_MODULE_T0_ID)
        .with_docking(2, DOCKING_MODULE_T0_ID)
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    for i in 0..SHIP_COUNT {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            LocalHexPosition::new(LEFT_SECTOR, Vec2::new(i as f32 * 10.0, 0.0)),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::AutoTrade,
        );
    }
    let mut app = universe.build();

    // All of them receive their orders at once
    run_ticks(&mut app, 2);
    let idle_ships = ships(&mut app)
        .into_iter()
        .filter(|x| is_idle(&app, *x))
        .count();
    assert_eq!(0, idle_ships);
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
            0 | 1 => {
                let position = if i % 3 == 0 { 0 } else { 1 + i % 7 };
                if let Some(task) = task_id(&app, ship, position) {
                    app.world_mut().write_message(CancelTaskCommand {
                        entity: ship.into(),
                        task,
                    });
                }
            }
            _ => {
                let sector = find_sector(&mut app, [LEFT_SECTOR, RIGHT_SECTOR][i % 2]);
                let position = move_to(sector, Vec2::new(-100.0, 20.0));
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
        .filter_map(|x| get::<Inventory>(app, *x).get(&item))
        .map(|x| x.planned_incoming + x.planned_selling)
        .sum()
}

/// Even if nobody is there to trade with them.
#[test]
fn stations_start_producing_whatever_they_have_materials_for() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(0.0, 0.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            2,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    let mut app = universe.build();
    let forge = find_by_name(&mut app, "Forge");
    let metals_before = stored(&app, forge, REFINED_METALS_ITEM_ID);

    run_until(&mut app, 210, "two production runs", |app| {
        stored(app, forge, REFINED_METALS_ITEM_ID) == metals_before + 2 * 13
    });
}

/// They need less of them to make the same amount of goods.
#[test]
fn better_modules_are_the_first_to_get_scarce_materials() {
    const MODULE_T1: ProductionModuleId =
        ProductionModuleId::from_name("refined_metals_production_module_t1");
    const RECIPE_T1: RecipeId = RecipeId::from_name("refined_metals_recipe_t1");

    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    let forge = universe
        .stations
        .add(left(0.0, 0.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            1,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        )
        .with_production(1, MODULE_T1, RECIPE_T1);
    forge.inventory = Some(InventorySaveData {
        items: vec![(IRON_ORE_ITEM_ID, 9), (ENERGY_CELL_ITEM_ID, 100)],
    });
    let mut app = universe.build();
    let forge = find_by_name(&mut app, "Forge");
    let running = |app: &App| {
        [REFINED_METALS_PRODUCTION_MODULE_T0_ID, MODULE_T1].map(|x| {
            let modules = &get::<ProductionFacility>(app, forge).modules;
            modules[&x.into()].running_recipes.len()
        })
    };
    run_ticks(&mut app, 1);
    assert_eq!([0, 1], running(&app));

    give(&mut app, forge, IRON_ORE_ITEM_ID, 5);
    app.world_mut()
        .write_message(InventoryForProductionChangedEvent::new(forge));
    run_ticks(&mut app, 1);
    assert_eq!([1, 1], running(&app));
}

#[test]
fn finished_production_runs_wait_for_storage_space() {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    universe
        .stations
        .add(left(0.0, 0.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            2,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    let mut app = universe.build();
    let forge = find_by_name(&mut app, "Forge");
    let running = |app: &App| {
        get::<ProductionFacility>(app, forge).modules
            [&REFINED_METALS_PRODUCTION_MODULE_T0_ID.into()]
            .running_recipes
            .len()
    };
    // Leave some space for exactly 50 metals
    let limit = get::<Inventory>(&app, forge)
        .get(&REFINED_METALS_ITEM_ID)
        .and_then(|x| x.storage_limit)
        .unwrap();
    let metals = stored(&app, forge, REFINED_METALS_ITEM_ID);
    give(&mut app, forge, REFINED_METALS_ITEM_ID, limit - 50 - metals);
    let ore = stored(&app, forge, IRON_ORE_ITEM_ID);
    take(&mut app, forge, IRON_ORE_ITEM_ID, ore - 15);
    assert_eq!(2, running(&app));

    // There's enough ore for three more runs, but only the yields of three out of all five fit in there.
    run_ticks(&mut app, 1000);
    assert_eq!(
        limit - 50 + 3 * 13,
        stored(&app, forge, REFINED_METALS_ITEM_ID)
    );
    assert_eq!(0, stored(&app, forge, IRON_ORE_ITEM_ID));
    assert_eq!(2, running(&app));

    // Just enough for one of them
    take(&mut app, forge, REFINED_METALS_ITEM_ID, 2);
    run_ticks(&mut app, 1);
    assert_eq!(limit, stored(&app, forge, REFINED_METALS_ITEM_ID));
    assert_eq!(1, running(&app));

    take(&mut app, forge, REFINED_METALS_ITEM_ID, 50);
    run_ticks(&mut app, 1);
    assert_eq!(limit - 50 + 13, stored(&app, forge, REFINED_METALS_ITEM_ID));
    assert_eq!(0, running(&app));
}

/// Removes items from an inventory, just like someone who bought them.
fn take(app: &mut App, entity: Entity, item: ItemId, amount: u32) {
    app.world_mut()
        .resource_scope::<ItemManifest, _>(|world, items| {
            world
                .get_mut::<Inventory>(entity)
                .unwrap()
                .remove_item(item, amount, &items);
        });
    app.world_mut()
        .write_message(InventoryForProductionChangedEvent::new(entity));
}

/// A station with nothing but a construction site, and everything it takes to turn that into a running business.
fn create_construction_economy(additional_modules: Vec<ConstructableModuleId>) -> App {
    let mut modules = vec![
        ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
        ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID),
    ];
    modules.extend(additional_modules);

    let faction = PersistentFactionId::next();
    let mut universe =
        create_test_app().with_setup(move |app| use_mock_ship_templates(app, faction));
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(ENOUGH_ENERGY_CELLS);
    universe
        .stations
        .add(left(0.0, 150.0), "Mine", faction)
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID]);
    universe
        .stations
        .add(left(0.0, -150.0), "Consumer", faction)
        .with_basic_modules()
        .with_buys(vec![REFINED_METALS_ITEM_ID]);
    universe
        .stations
        .add(left(150.0, 0.0), "New Station", faction)
        .with_construction_site(modules);

    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(100.0, 0.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );
    for i in 0..3 {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(i as f32 * 10.0, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::AutoTrade,
        );
    }
    universe.build()
}

/// Everything that's bought, except for what's only there for the workers.
fn ingredients(orders: &BuyOrders) -> Vec<ItemId> {
    let supplies = [MEAL_ITEM_ID, TOOL_ITEM_ID, GADGET_ITEM_ID];
    let items = orders.orders().keys().copied();
    items.filter(|x| !supplies.contains(x)).collect()
}

#[test]
fn newly_built_stations_run_their_own_business() {
    let mut app = create_construction_economy(vec![ConstructableModuleId::ProductionModule(
        REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    )]);
    let station = find_by_name(&mut app, "New Station");
    let consumer = find_by_name(&mut app, "Consumer");
    let consumer_stock_before = stored(&app, consumer, REFINED_METALS_ITEM_ID);
    assert!(get::<BuyOrders>(&app, station).is_empty());
    assert!(get::<SellOrders>(&app, station).is_empty());

    // Prices start out high for as long as there's not much in stock, so this avoids waiting for them to drop.
    let mut consumer_orders = app.world_mut().get_mut::<BuyOrders>(consumer).unwrap();
    let order = consumer_orders.orders.get_mut(&REFINED_METALS_ITEM_ID);
    let order = order.unwrap();
    order.price_setting = PriceSetting::Fixed(10_000);
    order.price = 10_000;

    run_until(&mut app, 20_000, "the station to be built", |app| {
        app.world().get::<ProductionFacility>(station).is_some()
    });
    run_ticks(&mut app, 1);
    let buys = get::<BuyOrders>(&app, station);
    assert_eq!([IRON_ORE_ITEM_ID], *ingredients(buys));
    assert!(buys.orders()[&IRON_ORE_ITEM_ID].amount > 0);
    let sells = get::<SellOrders>(&app, station).orders();
    assert_eq!(1, sells.len());
    assert!(sells.contains_key(&REFINED_METALS_ITEM_ID));

    run_until(&mut app, 20_000, "ore to be delivered", |app| {
        stored(app, station, IRON_ORE_ITEM_ID) > 0
    });
    run_until(&mut app, 20_000, "metals to be produced", |app| {
        stored(app, station, REFINED_METALS_ITEM_ID) > 0
    });
    run_until(&mut app, 20_000, "metals to be sold", |app| {
        stored(app, consumer, REFINED_METALS_ITEM_ID) > consumer_stock_before
    });
}

/// Shipyards are neither producing nor consuming anything regularly, but the metals they require are produced on their own.
#[test]
fn additional_modules_update_the_orders() {
    let mut app = create_construction_economy(vec![
        ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
        ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID),
    ]);
    let station = find_by_name(&mut app, "New Station");
    let site = single::<ConstructionSite>(&mut app);
    for item in [REFINED_METALS_ITEM_ID, WAFER_ITEM_ID, SILICA_ITEM_ID] {
        give(&mut app, site, item, 1000);
    }

    run_until(&mut app, 20_000, "the first module", |app| {
        app.world().get::<ProductionFacility>(station).is_some()
    });
    let ore_before = get::<BuyOrders>(&app, station).orders()[&IRON_ORE_ITEM_ID].buy_up_to;
    run_until(&mut app, 20_000, "the second module", |app| {
        app.world().get::<Shipyard>(station).is_some()
    });

    let buys = get::<BuyOrders>(&app, station);
    let ingredients = ingredients(buys);
    assert_eq!(3, ingredients.len());
    for item in [IRON_ORE_ITEM_ID, WAFER_ITEM_ID, SILICA_ITEM_ID] {
        assert!(ingredients.contains(&item));
    }
    // The workers need more supplies as well, but these don't take up a lot of space
    let half = ore_before * 2 / 4;
    let ore = buys.orders()[&IRON_ORE_ITEM_ID].buy_up_to;
    assert!(
        (half * 9 / 10..=half).contains(&ore),
        "The storage is now shared by four instead of two items: {ore} instead of {ore_before}"
    );
    let metals = &get::<SellOrders>(&app, station).orders()[&REFINED_METALS_ITEM_ID];
    assert!(
        metals.keep_at_least > 0,
        "The shipyard needs some of the metals"
    );
}

/// The outcome of a tick may never depend on thread timings, as multiplayer would be impossible otherwise.
#[test]
fn simulation_is_deterministic() {
    fn simulate() -> Vec<(Vec2, u32, u32)> {
        let mut app = create_economy_in(create_test_app().with_threads());
        run_ticks(&mut app, 1500);
        ships(&mut app)
            .into_iter()
            .map(|x| {
                (
                    position_of(&app, x).local_position,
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
/// That's what the graphics crate is there for.
#[test]
fn simulation_does_not_care_how_things_look() {
    let mut app = create_economy();
    run_ticks(&mut app, 100);

    assert_eq!(0, count::<Or<(With<Sprite>, With<Transform>)>>(&mut app));
}

#[test]
fn all_simulation_systems_have_an_explicit_order() {
    let expected = simulation_system_order(None);
    assert!(expected.len() > 50);

    // Systems without an explicit order are shuffled, so they would end up somewhere else.
    for seed in 0..5 {
        assert_eq!(expected, simulation_system_order(Some(seed)));
    }
}
