//! Saving and loading a universe must neither lose nor change anything, no matter what's going on at that moment.

use bevy::app::AppExit;
use bevy::prelude::{
    App, Component, Entity, Mut, Name, OnEnter, Resource, State, Vec2, With, World,
};
use common::commands::{LaunchInvasionCommand, OpenGateCommand, TaskInsertionMode};
use common::components::celestials::Celestial;
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::{
    Asteroid, CargoCrate, ClosedGate, ConstructionSite, DockingBay, Engine, EvilGate,
    EvilGateBehavior, EvilGateSettings, Gate, Generator, Health, IconImage, IconSign, InSector,
    IsDocked, LocalPlayerFaction, Sector, Ship, ShipIcon, Station, StationIcon, SubIcon, Wreck,
};
use common::events::{ShipIsInTroubleEvent, Trouble};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipDesign, Version,
};
use common::session_data::{
    FleetOrder, Fleets, ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
    ShipTemplateId, Wars,
};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::states::ApplicationState;
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_id_map::GateIdMap;
use common::types::entity_wrappers::{GateEntity, TypedEntity};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_position::MapPosition;
use common::types::map_settings::{
    BeltFrequency, GateFrequency, MapSettings, OreSettings, Percentage,
};
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentAsteroidId, PersistentEvilGateId, PersistentFactionId,
    PersistentGateId,
};
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::types::ship_role::{DefaultShipRole, ShipRole};
use common::types::ship_tasks::{
    Attack, DockAtEntity, DropCargo, ExchangeWares, Follow, MoveToEntity, MoveToSector,
    TransferItems,
};
use common::types::station_repairs::StationRepairs;
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};
use economy::{ExchangeWareData, Inventory, PriceSetting};
use game_data::{
    AMMUNITION_ITEM_ID, COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, ConstructableModuleId,
    DOCKING_MODULE_T0_ID, DefenseModuleId, ENERGY_CELL_ITEM_ID, GADGET_ITEM_ID, GAS_COLLECTOR_ID,
    GeneratorUpgradeId, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemId, MEAL_ITEM_ID,
    ORE_BAY_ID, ORE_MINING_LASER_ID, PlanetBuildingId, RECYCLING_MODULE_T1_ID,
    REFINED_METALS_ITEM_ID, REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID,
    RecipeId, SHIP_HULL_MINER_ID, SHIPYARD_MODULE_T0_ID, SILICA_ITEM_ID, STORAGE_MODULE_T0_ID,
    ShipHullManifest, ShipModuleManifest, TOOL_ITEM_ID, WAFER_ITEM_ID,
};
use hexx::Hex;
use persistence::data::*;
use rstest::rstest;
use save_games::{
    LoadingBudget, MinStepDuration, SaveFileCommand, SaveFileStatus, SavedUntil, create_snapshot,
    load_universe,
};
use ship_ai::{ChangeRoleCommand, ResupplyFleetCommand, ShipAiPlugin};
use simulation::plugin::SimulationPlugin;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use test_utils::helpers::*;
use test_utils::test_app::{
    FIGHTER_SHIP_CONFIG_ID, TUG_SHIP_CONFIG_ID, TestApp, add_ship_template,
};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::gate_builder::closed_gate;
use universe_builder::sector_builder::{IndividualSectorBuilder, SectorAsteroidBuilder};

const CHANGED_TEMPLATE: ShipTemplateId = ShipTemplateId::from_name("changed");
const DELETED_TEMPLATE: ShipTemplateId = ShipTemplateId::from_name("deleted");
/// Shipyards are able to build this one.
const REPLACEMENT_SHIP_CONFIG_ID: ShipConfigId = ShipConfigId::from_name("replacement");
const COURIERS: u32 = 5;

/// What the universe looked like before its first tick.
#[derive(Resource)]
struct SnapshotAfterLoading(UniverseSaveData);

fn create_test_app() -> TestApp {
    TestApp::default()
        .with_threads()
        .with_one_tick_per_update()
        .with_setup(|app| {
            app.add_plugins((SimulationPlugin, ShipAiPlugin));
            app.add_systems(OnEnter(ApplicationState::InGame), |world: &mut World| {
                let snapshot = create_snapshot(world);
                world.insert_resource(SnapshotAfterLoading(snapshot));
            });
        })
}

fn is_in_game(app: &App) -> bool {
    app.world().resource::<State<ApplicationState>>().get() == &ApplicationState::InGame
}

/// Replaces the universe with the given one, and returns what it looks like before the first tick.
fn load(app: &mut App, data: UniverseSaveData) -> UniverseSaveData {
    app.world_mut().remove_resource::<SnapshotAfterLoading>();
    load_universe(app.world_mut(), data);
    wait_for_loaded_universe(app)
}

fn wait_for_loaded_universe(app: &mut App) -> UniverseSaveData {
    run_until(app, 100, "the universe to be loaded", |app| {
        is_in_game(app) && app.world().contains_resource::<SnapshotAfterLoading>()
    });
    app.world_mut()
        .remove_resource::<SnapshotAfterLoading>()
        .unwrap()
        .0
}

/// Not even the last digit of a number may change.
fn assert_equal(expected: UniverseSaveData, actual: UniverseSaveData, context: &str) {
    let to_text =
        |x| ron::ser::to_string_pretty(x, ron::ser::PrettyConfig::default().struct_names(true));
    let expected = to_text(&expected).unwrap();
    let actual = to_text(&actual).unwrap();

    let expected: Vec<_> = expected.lines().collect();
    let actual: Vec<_> = actual.lines().collect();
    for (i, (a, b)) in expected.iter().zip(&actual).enumerate() {
        if a != b {
            let start = i.saturating_sub(25);
            panic!(
                "Difference in line {i} ({context})!\nExpected:\n{}\n\nActual:\n{}",
                expected[start..(i + 5).min(expected.len())].join("\n"),
                actual[start..(i + 5).min(actual.len())].join("\n"),
            );
        }
    }
    assert_eq!(expected.len(), actual.len(), "{context}");
}

fn asteroids() -> SectorAsteroidBuilder {
    let mut asteroids = SectorAsteroidBuilder::new().with_average_velocity(Vec2::X);
    asteroids.asteroid_materials.push(IRON_ORE_ITEM_ID);
    for i in 0..20 {
        asteroids.live_asteroids.push(AsteroidSaveData {
            id: PersistentAsteroidId::next(),
            manifest_id: IRON_ASTEROID_ID,
            ore_item_id: IRON_ORE_ITEM_ID,
            ore_current: 30 + i,
            ore_max: 60,
            position: Vec2::new(-100.0 + i as f32 * 10.0, -50.0),
            rotation: i as f32 * 0.1,
            velocity: Vec2::new(0.5, 0.1),
            angular_velocity: 0.0001,
            lifetime: SimulationTimestamp::from(i as u64 * 10_000),
            origin: None,
        });
    }
    asteroids
}

/// Ships were able to mine ore when this faction came up with them. Nowadays, they harvest gas.
fn design_ships(app: &mut App, faction: PersistentFactionId) {
    let world = app.world_mut();
    world.resource_scope(|world, mut templates: Mut<ShipConfigurationManifest>| {
        let create = |id, version, weapon, role| {
            let design = ShipDesign {
                name: format!("Ship {version}"),
                hull: SHIP_HULL_MINER_ID,
                // There's an empty slot in between
                modules: vec![Some(weapon), None, Some(ORE_BAY_ID)],
                ammunition: 7,
                icon: ShipIcon {
                    sub_icons: vec![SubIcon {
                        image: IconImage::Sign(IconSign::Star),
                        position: Vec2::new(1.5, -12.0),
                        size: 7.25,
                    }],
                },
                role,
            };
            let id = ShipConfigId { id, version };
            ShipConfiguration::new(id, design, world.resource(), world.resource()).unwrap()
        };
        for id in [CHANGED_TEMPLATE, DELETED_TEMPLATE] {
            let version = Version::default();
            let role = DefaultShipRole::MineClosestOre;
            let configuration = create(id, version, ORE_MINING_LASER_ID, role);
            let mut template = ShipTemplate::new(faction, configuration);
            let role = DefaultShipRole::HarvestClosestGas;
            template.add_as_latest(create(id, version.next(), GAS_COLLECTOR_ID, role));
            template.is_deleted = id == DELETED_TEMPLATE;
            templates.insert(id, template);
        }
    });
}

/// Somebody has already started to mine one of the asteroids.
fn asteroid_belt() -> AsteroidBeltSaveData {
    let mut belt = iron_asteroid_belt(450.0, &[500, 20, 400, 300]);
    belt.asteroids[0].ore_current = 123;
    belt
}

/// Contains everything that could possibly happen inside a universe.
fn create_busy_universe() -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app().with_setup(move |app| design_ships(app, faction));

    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_asteroids(asteroids())
        .with_owner(faction);
    let planet = |position| {
        let ores = vec![IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID];
        SectorCelestialBuilder::new(CelestialKindSaveData::Terrestrial { ores }, position)
    };
    let new_colony = planet(Vec2::new(0.0, -120.0));
    let colony = planet(Vec2::new(-210.0, -210.0));
    let [new_colony_id, colony_id] = [new_colony.id, colony.id];
    universe
        .sectors
        .add(RIGHT_SECTOR)
        .with_position(MapPosition::new(295, 7))
        .with_size(SectorSize::LARGEST)
        .with_celestial(
            SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
        )
        .with_celestial(new_colony)
        .with_celestial(colony)
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::GasGiant {
                resources: vec![HYDROGEN_ITEM_ID],
            },
            Vec2::new(180.0, 0.0),
        ))
        .with_asteroid_belt(asteroid_belt())
        .with_owner(faction)
        // Nobody delivers any new ones, so it becomes neutral at some point
        .with_energy_cells(100);
    universe
        .gate_pairs
        .add(left(250.0, 0.0), right(-250.0, 0.0));
    let goods = [(IRON_ORE_ITEM_ID, 5000), (REFINED_METALS_ITEM_ID, 100)];
    let closed_gates = &mut universe.gate_pairs;
    let closed_gates = closed_gates.add_closed(left(-250.0, 50.0), right(250.0, 50.0), goods);
    let left_side = closed_gates.from.closed.as_mut().unwrap();
    left_side.suppliers.push(faction);
    left_side.delivered_goods.items.push((IRON_ORE_ITEM_ID, 7));
    // This one is orbiting around the star, and there's nothing on the other side yet
    let goods = [(HYDROGEN_ITEM_ID, 100)];
    let mut gate = closed_gate(PersistentGateId::next(), right(0.0, 300.0), goods);
    let closed = gate.closed.as_mut().unwrap();
    closed.delivered_goods.items.push((HYDROGEN_ITEM_ID, 3));
    closed.suppliers.push(faction);
    universe.unexplored_gates.push(UnexploredGateSaveData {
        gate,
        leads_to: Hex::new(1, 1),
        leads_to_name: "Vega B".into(),
        leads_to_position: MapPosition::new(-20, 317),
    });

    universe
        .stations
        .add(right(0.0, -120.0), "New Colony", faction)
        .with_new_colony(new_colony_id);
    universe
        .stations
        .add(right(-210.0, -210.0), "Colony", faction)
        .with_colony(colony_id)
        .with_production(
            2,
            PlanetBuildingId::from_name("iron_ore_mine"),
            RecipeId::from_name("iron_ore_recipe_mine"),
        )
        .with_construction_site(vec![ConstructableModuleId::PlanetBuilding(
            PlanetBuildingId::from_name("storage"),
        )]);
    let forge = universe
        .stations
        .add(left(0.0, 150.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        )
        .with_construction_site(vec![
            ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
            ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
        ]);
    // One of the old ones isn't needed anymore once the new ones are done
    let site = forge.construction_site.as_mut().unwrap();
    let started = &mut site.queue[0];
    (started.progress, started.next_step) = (200.0, 3);
    site.replaced_modules = vec![(
        ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
        1,
    )];
    let station = forge.id;
    forge.icon = StationIcon {
        main_image: Some(IconImage::Item(REFINED_METALS_ITEM_ID)),
        main_position: Vec2::new(0.0, -1.5),
        sub_icons: vec![SubIcon {
            image: IconImage::Sign(IconSign::Lightning),
            position: Vec2::new(4.8, 8.5),
            size: 6.1,
        }],
    };
    forge.workforce = WorkforceSaveData {
        happiness: 123,
        declined_supplies: vec![GADGET_ITEM_ID, TOOL_ITEM_ID],
        ..Default::default()
    };
    universe
        .stations
        .add(right(0.0, 180.0), "Trader", faction)
        .with_basic_modules()
        .with_sells(vec![SILICA_ITEM_ID, WAFER_ITEM_ID, IRON_ORE_ITEM_ID])
        .with_buys(vec![HYDROGEN_ITEM_ID, REFINED_METALS_ITEM_ID]);

    universe
        .stations
        .add(left(200.0, 200.0), "Outpost", faction);
    add_wrecks(&mut universe, faction);

    universe
        .stations
        .add(left(-150.0, 0.0), "Shipyard", faction)
        .with_shipyard(2, SHIPYARD_MODULE_T0_ID)
        .with_ship_order(DELETED_TEMPLATE, 1)
        .with_ship_order(CHANGED_TEMPLATE, 1)
        .with_ship_order(MOCK_TRANSPORT_SHIP_CONFIG_ID.id, 1)
        .with_ship_order(MOCK_MINING_SHIP_CONFIG_ID.id, 3)
        .with_ship_order(MOCK_HARVESTING_SHIP_CONFIG_ID.id, 1)
        .with_ship_order(MOCK_CONSTRUCTION_SHIP_CONFIG_ID.id, 1)
        .with_ship_order(MOCK_TRANSPORT_SHIP_CONFIG_ID.id, 2)
        .with_storage(2, STORAGE_MODULE_T0_ID)
        .with_docking(3, DOCKING_MODULE_T0_ID);

    for i in 0..15 {
        let mut add_ship = |config, position, name, behavior| {
            universe.add_ship(config, position, &format!("{name} {i}"), behavior);
        };
        let offset = i as f32 * 10.0;
        add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(offset, 0.0),
            "Trader",
            ShipBehaviorSaveData::AutoTrade,
        );
        add_ship(
            MOCK_MINING_SHIP_CONFIG_ID,
            left(offset, 10.0),
            "Miner",
            ShipBehaviorSaveData::AutoMine {
                mined_ore: IRON_ORE_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
        );
        // They arrive all at once, and only some of them are able to harvest at the same time
        for name in ["Harvester", "Other Harvester"] {
            add_ship(
                MOCK_HARVESTING_SHIP_CONFIG_ID,
                right(120.0, 0.0),
                name,
                ShipBehaviorSaveData::AutoHarvest {
                    harvested_gas: HYDROGEN_ITEM_ID,
                    state: AutoMineStateSaveData::Mining,
                },
            );
        }
    }
    for (name, assignment) in [
        (
            "Supplier",
            TradeAssignment::Supplier {
                building: SuppliedBuilding::Station(station),
                at_any_price: true,
            },
        ),
        (
            "Generator Supplier",
            TradeAssignment::Supplier {
                building: SuppliedBuilding::Generator(LEFT_SECTOR),
                at_any_price: false,
            },
        ),
        ("Seller", TradeAssignment::Seller { station }),
        (
            "Station Trader",
            TradeAssignment::StationTrader {
                station,
                at_any_price: true,
            },
        ),
    ] {
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(0.0, 50.0),
            0.0,
            name,
            ShipBehaviorSaveData::AssignedTrade { assignment },
            faction,
        );
    }
    for id in [CHANGED_TEMPLATE, DELETED_TEMPLATE] {
        universe.add_ship(
            ShipConfigId::initial_version_of(id),
            left(0.0, 30.0),
            "Old Miner",
            ShipBehaviorSaveData::AutoMine {
                mined_ore: IRON_ORE_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
        );
    }
    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 20.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );
    universe.add_ship(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        right(0.0, -200.0),
        "Idler",
        ShipBehaviorSaveData::HoldPosition,
    );
    universe.add_ship(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        left(0.0, 40.0),
        "Escort",
        ShipBehaviorSaveData::HoldPosition,
    );

    for i in 0..COURIERS {
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(-200.0, 30.0),
            0.0,
            format!("Courier {i}"),
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    let forge = find_by_name(&mut app, "Forge");
    give(&mut app, forge, MEAL_ITEM_ID, 50);
    follow(&mut app, "Escort", "Trader 0");
    deliver_to_closed_gate(&mut app);
    drop_cargo(&mut app);
    app
}

/// One of them is close to the station, and two others have to get through the gate.
fn add_wrecks(universe: &mut TestApp, faction: PersistentFactionId) {
    let station = universe
        .stations
        .add(left(200.0, -100.0), "Recycling Station", faction)
        .with_basic_modules()
        .with_recycling(2, RECYCLING_MODULE_T1_ID);
    let energy = (ENERGY_CELL_ITEM_ID, 1_000);
    station.inventory = Some(InventorySaveData {
        items: vec![energy],
    });
    let id = station.id;
    for (i, station) in [None, Some(id), None].into_iter().enumerate() {
        universe.ships.add(
            TUG_SHIP_CONFIG_ID,
            left(150.0, -50.0 - 10.0 * i as f32),
            0.0,
            format!("Tug {i}"),
            ShipBehaviorSaveData::AutoRecycle { station },
            faction,
        );
    }
    let config = MOCK_MINING_SHIP_CONFIG_ID;
    for (position, items) in [
        (left(150.0, 50.0), Vec::new()),
        (left(160.0, -50.0), Vec::new()),
        (left(170.0, -60.0), Vec::new()),
        (left(180.0, -40.0), Vec::new()),
        (right(-200.0, -30.0), vec![(IRON_ORE_ITEM_ID, 3)]),
        (right(-180.0, -40.0), Vec::new()),
    ] {
        universe.add_wreck(config, position, items);
    }
}

/// All of them arrive at the same time, and none of them has to wait.
fn deliver_to_closed_gate(app: &mut App) {
    let world = app.world_mut();
    let mut gates = world.query_filtered::<(Entity, &ClosedGate), With<Gate>>();
    let mut gates = gates.iter(world);
    // The other one with suppliers doesn't need any ore
    let needs_ore = |x: &ClosedGate| x.required_goods.contains_key(&IRON_ORE_ITEM_ID);
    let gate = gates.find(|(_, x)| !x.suppliers.is_empty() && needs_ore(x));
    let (gate, _) = gate.unwrap();
    for i in 0..COURIERS {
        let ship = find_by_name(app, &format!("Courier {i}"));
        give(app, ship, IRON_ORE_ITEM_ID, 10);
        let data = ExchangeWareData::Sell(IRON_ORE_ITEM_ID, 10);
        let task = TransferItems::new(GateEntity::from(gate).into(), data);
        command(app, ship, task, TaskInsertionMode::Append);
        let sector = find_sector(app, RIGHT_SECTOR).into();
        command(
            app,
            ship,
            MoveToSector { sector },
            TaskInsertionMode::Append,
        );
    }
}

/// Some of it is useful for the others, but nobody ever takes the rest.
fn drop_cargo(app: &mut App) {
    let ship = find_by_name(app, "Idler");
    let sector = find_sector(app, RIGHT_SECTOR).into();
    for item in [REFINED_METALS_ITEM_ID, ENERGY_CELL_ITEM_ID] {
        give(app, ship, item, 10);
    }
    for i in 0..8 {
        let item = [REFINED_METALS_ITEM_ID, ENERGY_CELL_ITEM_ID][i % 2];
        let position = Vec2::new((i % 2) as f32 * 100.0, -230.0);
        let task = DropCargo::new(SectorPosition::new(sector, position), item, 2);
        command(app, ship, task, TaskInsertionMode::Append);
    }
}

fn follow(app: &mut App, ship: &str, target: &str) {
    let [ship, target] = [ship, target].map(|x| find_by_name(app, x));
    let target = target.into();
    command(app, ship, Follow { target }, TaskInsertionMode::Append);
}

fn task_name(task: &TaskSaveData) -> String {
    let text = format!("{task:?}");
    text.split([' ', '{']).next().unwrap().to_string()
}

/// Both those with a sector on the other side, and those without one.
fn closed_gates(data: &UniverseSaveData) -> impl Iterator<Item = &ClosedGateSaveData> {
    let gates = data.gate_pairs.iter().flat_map(|x| [&x.from, &x.to]);
    gates
        .chain(data.unexplored_gates.iter().map(|x| &x.gate))
        .filter_map(|x| x.closed.as_ref())
}

/// Remembers which special cases have been part of a snapshot, otherwise this test wouldn't be worth much.
fn collect_encountered_cases(data: &UniverseSaveData, cases: &mut HashSet<String>) {
    let mut add = |condition: bool, name: &str| {
        if condition {
            cases.insert(name.to_string());
        }
    };

    for ship in &data.ships {
        let active_task = ship.active_task.as_ref().map(|x| &x.task);
        if let Some(task) = active_task {
            add(true, &format!("active {}", task_name(task)));
        }
        // That one is done as soon as it's active
        let mut planned_tasks = ship.queued_tasks.iter().map(|x| &x.task);
        add(
            planned_tasks.any(|x| matches!(x, TaskSaveData::RecycleWreck { .. })),
            "planned RecycleWreck",
        );
        add(ship.docked_at.is_some(), "docked ship");
        add(!ship.inventory.items.is_empty(), "cargo");
        add(
            matches!(
                active_task,
                Some(TaskSaveData::UseGate {
                    traversal_state: GateTraversalSaveData::TraversingLine,
                    ..
                })
            ),
            "ship in between two gates",
        );
    }
    for station in &data.stations {
        add(!station.docking_bay.dock_queue.is_empty(), "dock queue");
        add(!station.docking_bay.inbound.is_empty(), "inbound ship");
        add(!station.docking_bay.outbound.is_empty(), "outbound ship");
        if let Some(site) = &station.construction_site {
            add(
                site.queue.iter().any(|x| x.progress > 0.0),
                "construction progress",
            );
            add(!site.inventory.items.is_empty(), "construction materials");
        }
        let workforce = &station.workforce;
        add(workforce.happiness > 200, "happy workers");
        add(!workforce.supplied_until.is_empty(), "supplied workers");
        add(!workforce.declined_supplies.is_empty(), "declined supplies");
        for module in station.production_modules.iter().flat_map(|x| &x.modules) {
            add(!module.running_recipes.is_empty(), "running recipe");
        }
        for module in station.shipyard_modules.iter().flat_map(|x| &x.modules) {
            add(!module.active.is_empty(), "ship under construction");
        }
    }
    for gate in closed_gates(data) {
        add(!gate.delivered_goods.items.is_empty(), "goods for a gate");
        add(!gate.suppliers.is_empty(), "supplied gate");
    }
    add(!data.cargo_crates.is_empty(), "cargo crate");
    add(!data.wrecks.is_empty(), "wreck");
    for wreck in &data.wrecks {
        add(wreck.tugged_by.is_some(), "tugged wreck");
        let step = wreck.pulled_by.as_ref().map(|x| x.step.is_some());
        add(step == Some(false), "pulled wreck");
        add(step == Some(true), "running recycling");
    }
    for sector in &data.sectors {
        add(sector.size != SectorSize::NORMAL, "large sector");
        add(sector.owner.is_none(), "neutral sector");
        add(sector.owner.is_some(), "sector with an owner");
        if let Some(asteroids) = &sector.features.asteroids {
            add(
                !asteroids.respawning_asteroids.is_empty(),
                "respawning asteroid",
            );
            add(
                asteroids
                    .live_asteroids
                    .iter()
                    .any(|x| x.ore_current < x.ore_max),
                "mined asteroid",
            );
        }
        let celestials = sector.features.celestials.as_ref();
        if let Some(belt) = celestials.and_then(|x| x.asteroid_belt.as_ref()) {
            let mut asteroids = belt.asteroids.iter();
            let is_mined = asteroids.any(|x| x.ore_current < x.ore_max);
            add(is_mined, "mined asteroid in a belt");
        }
        for celestial in sector
            .features
            .celestials
            .iter()
            .flat_map(|x| &x.celestials)
        {
            let queue = &celestial.interaction_queue;
            add(!queue.interacting.is_empty(), "harvested gas giant");
            add(!queue.waiting.is_empty(), "ship waiting at a gas giant");
        }
    }
}

/// Sectors know what's inside of them, and positions are relative to a sector. Both of these need to be the same one.
fn assert_sectors_match_positions(app: &mut App) {
    fn check<T: Component>(app: &mut App) {
        let mut query = app
            .world_mut()
            .query::<(&InSector<T>, &SectorPosition, &Name)>();
        for (in_sector, position, name) in query.iter(app.world()) {
            assert_eq!(in_sector.sector(), position.sector, "{name}");
        }
    }

    check::<Asteroid>(app);
    check::<CargoCrate>(app);
    check::<Celestial>(app);
    check::<ConstructionSite>(app);
    check::<Gate>(app);
    check::<Generator>(app);
    check::<Ship>(app);
    check::<Station>(app);
    check::<Wreck>(app);
}

/// Every iteration continues with the loaded universe, so things would also break if anything that's not part of the
/// save data has been forgotten.
#[test]
fn nothing_changes_by_saving_and_loading() {
    let mut app = create_busy_universe();
    let mut cases = HashSet::new();

    for i in 0..150 {
        // The amount of ticks varies, so we don't always end up at the same point of recurring events.
        run_ticks(&mut app, 1 + i * 7 % 60);

        let expected = create_snapshot(app.world_mut());
        collect_encountered_cases(&expected, &mut cases);
        assert_sectors_match_positions(&mut app);
        let actual = load(&mut app, expected.clone());
        assert_sectors_match_positions(&mut app);
        assert_equal(expected, actual, &format!("iteration {i}"));
    }

    let mut cases: Vec<_> = cases.into_iter().collect();
    cases.sort();
    let expected_cases = [
        "active AwaitingSignal",
        "active Construct",
        "active DockAtEntity",
        "active DropCargo",
        "active ExchangeWares",
        "active Follow",
        "active HarvestGas",
        "active MineAsteroid",
        "active MoveToEntity",
        "active RequestAccess",
        "active TransferItems",
        "active TugWreck",
        "active Undock",
        "active UseGate",
        "cargo",
        "cargo crate",
        "construction materials",
        "construction progress",
        "declined supplies",
        "dock queue",
        "docked ship",
        "goods for a gate",
        "happy workers",
        "harvested gas giant",
        "inbound ship",
        "mined asteroid",
        "mined asteroid in a belt",
        "neutral sector",
        "outbound ship",
        "respawning asteroid",
        "running recipe",
        "running recycling",
        "sector with an owner",
        "ship in between two gates",
        "ship under construction",
        "supplied gate",
        "supplied workers",
        "planned RecycleWreck",
        "pulled wreck",
        "tugged wreck",
        "wreck",
    ];
    let missing: Vec<_> = expected_cases
        .iter()
        .filter(|x| !cases.iter().any(|y| y == *x))
        .collect();
    assert!(missing.is_empty(), "{missing:?} never happened: {cases:?}");

    let mut names = app.world_mut().query_filtered::<&Name, With<Ship>>();
    let names = names.iter(app.world()).filter(|x| x.as_str() == "Ship 2");
    assert_eq!(2, names.count(), "The shipyard should have built something");
}

/// Traders keep on moving to the other sector whilst someone is on the way to them.
fn create_universe_with_followers() -> App {
    let mut app = create_busy_universe();
    for i in 0..15 {
        let target = find_by_name(&mut app, &format!("Trader {i}"));
        for name in ["Miner", "Harvester"] {
            let ship = find_by_name(&mut app, &format!("{name} {i}"));
            let follow = MoveToEntity {
                target: TypedEntity::Ship(target.into()),
                stop_at_target: false,
                desired_distance_to_target: 0.0,
            };
            command(&mut app, ship, follow, TaskInsertionMode::Append);
        }
        follow(
            &mut app,
            &format!("Other Harvester {i}"),
            &format!("Trader {i}"),
        );
    }
    app
}

/// Some ships still have to finish what they were doing, others have just dropped it.
fn create_universe_with_new_roles() -> App {
    let mut app = create_busy_universe();
    run_ticks(&mut app, 100);
    for i in 0..15 {
        for (name, role) in [
            ("Trader", ShipRole::HoldPosition),
            ("Miner", ShipRole::Trade),
            ("Harvester", ShipRole::Trade),
        ] {
            let ship = find_by_name(&mut app, &format!("{name} {i}"));
            app.world_mut().write_message(ChangeRoleCommand {
                entity: ship.into(),
                role,
                cancel_tasks: i % 2 == 0,
            });
        }
    }
    app
}

/// The fight is neither about to start nor about to end, and some of the ships are only there because of an order.
fn create_universe_at_war() -> App {
    let mut universe = create_test_app();
    let factions = [(); 3].map(|_| PersistentFactionId::next());
    // Only the first one has somewhere to go once its ships are damaged
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR).with_owner(factions[0]);
    let shipyard = right(0.0, 200.0);
    let shipyard = universe.stations.add(shipyard, "Shipyard", factions[0]);
    shipyard
        .with_basic_modules()
        .with_shipyard(1, SHIPYARD_MODULE_T0_ID)
        .with_construction_site(Vec::new());
    shipyard.with_defense(1, DefenseModuleId::from_name("beam_defense_module_t1"));
    for i in 0..3 {
        // Its turrets need something to fire at
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            right(100.0 * i as f32, -200.0),
            0.0,
            "Lost Transporter",
            ShipBehaviorSaveData::HoldPosition,
            factions[1],
        );
    }
    let site = shipyard.construction_site.as_mut().unwrap();
    site.inventory.items = vec![(IRON_ORE_ITEM_ID, 5)];
    site.repairs = Some(StationRepairs {
        hull_points: 5_000,
        required_build_power: 1_000,
        materials: vec![(IRON_ORE_ITEM_ID, 10)],
        progress: 0.0,
        next_step: 0,
    });
    universe.ships.add(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        right(0.0, 150.0),
        0.0,
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
        factions[0],
    );
    let gate_pairs = &mut universe.gate_pairs;
    gate_pairs.add(left(0.0, 450.0), right(0.0, 450.0));
    for (faction, (x, y)) in [(-300.0, 0.0), (300.0, 0.0), (0.0, -300.0)]
        .into_iter()
        .enumerate()
    {
        for i in 0..20 {
            let offset = i as f32 * 15.0 - 150.0;
            let behavior = match i % 5 {
                0 => ShipBehaviorSaveData::HoldPosition,
                _ => ShipBehaviorSaveData::Guard,
            };
            let ship = universe.ships.add(
                FIGHTER_SHIP_CONFIG_ID,
                left(x + offset, y + offset),
                i as f32,
                format!("Fighter {faction} {i}"),
                behavior,
                factions[faction],
            );
            ship.inventory.items = vec![(AMMUNITION_ITEM_ID, 40 + i)];
        }
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: factions[0],
    });
    let fighter = app.world().resource::<ShipConfigurationManifest>();
    let fighter = fighter.get_by_id(&FIGHTER_SHIP_CONFIG_ID).unwrap();
    let mut materials = fighter.computed_stats.building_materials.clone();
    let parts = ["fighter", "kinetic_gun"];
    add_ship_template(
        &mut app,
        REPLACEMENT_SHIP_CONFIG_ID,
        factions[0],
        &parts,
        10,
    );
    let templates = app.world().resource::<ShipConfigurationManifest>();
    let replacement = templates.get_by_id(&REPLACEMENT_SHIP_CONFIG_ID).unwrap();
    materials.extend(replacement.computed_stats.required_materials.clone());
    let shipyard = find_by_name(&mut app, "Shipyard");
    for material in materials {
        give(&mut app, shipyard, material.item_id, 100 * material.amount);
    }
    let [a, b, c] = factions;
    let mut wars = app.world_mut().resource_mut::<Wars>();
    wars.start(a, b);
    // The first two have to win against each other before they get any help
    wars.start(b, c);

    // The order of the first fleet is about to be done, while the others have to wait for a while
    for (owner, faction) in factions.into_iter().enumerate() {
        let position = left(20.0, 30.0);
        let order = match owner {
            0 => FleetOrder::Move(position),
            1 => FleetOrder::Clear(position),
            _ => FleetOrder::Defend(position),
        };
        let fleet = app
            .world_mut()
            .resource_scope(|world, mut fleets: Mut<Fleets>| {
                let mut next_ids = world.resource_mut::<NextPersistentIds>();
                let id = fleets.create(faction, format!("Fleet {owner}"), &mut next_ids);
                let fleet = fleets.get_mut(id).unwrap();
                for order in [order, FleetOrder::Defend(left(-20.0, 30.0))] {
                    fleet.add_order(order, TaskInsertionMode::Append);
                }
                fleet.supplies.retreat_below = 40;
                fleet.supplies.is_retreating = owner == 0;
                // The first one gets its reserve and everything the shipyard is able to build, the last one gets nobody
                let ships = [FIGHTER_SHIP_CONFIG_ID, REPLACEMENT_SHIP_CONFIG_ID];
                fleet.set_wanted_ships(ships.map(|x| (x.id, 12)));
                fleet.supplies.is_requesting_ships = owner != 2;
                id
            });
        for i in (0..20).filter(|x| x % 5 == 1) {
            let ship = find_by_name(&mut app, &format!("Fighter {owner} {i}"));
            app.world_mut().write_message(ChangeRoleCommand {
                entity: ship.into(),
                role: ShipRole::Fleet(fleet),
                cancel_tasks: true,
            });
        }
    }

    for owner in [0, 2] {
        let ship = find_by_name(&mut app, &format!("Fighter {owner} 2"));
        app.world_mut().write_message(ChangeRoleCommand {
            entity: ship.into(),
            role: ShipRole::FleetReserve,
            cancel_tasks: true,
        });
    }

    // Usually, the others make short work of whoever is that damaged
    for i in 0..5 {
        let ship = find_by_name(&mut app, &format!("Fighter 0 {i}"));
        let health = get::<Health>(&app, ship).clone();
        let health = health.with_damage(60, 0, SimulationTimestamp::from(1));
        app.world_mut().entity_mut(ship).insert(health);
        app.world_mut().write_message(ShipIsInTroubleEvent {
            ship: ship.into(),
            trouble: Trouble::BadlyDamaged,
        });
    }

    // The fight there is over, so the builder takes care of it. Some materials are still missing
    let health = get::<Health>(&app, shipyard).clone();
    let hull = health.max_hull() / 2;
    let health = health.with_damage(hull, 0, SimulationTimestamp::from(1));
    app.world_mut().entity_mut(shipyard).insert(health);

    for i in [5, 10, 15] {
        let [ship, target] =
            [0, 1].map(|x| find_by_name(&mut app, &format!("Fighter {x} {i}")).into());
        let attack = Attack {
            target: TypedEntity::Ship(target),
            pursue: true,
        };
        command(
            &mut app,
            Entity::from(ship),
            attack,
            TaskInsertionMode::Append,
        );
    }

    // Everyone has joined their fleet after that. The first one gets repairs before it does anything else
    app.update();
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let (fleet, first) = fleets.iter_mut().next().unwrap();
    first.start_resupply();
    app.world_mut()
        .write_message(ResupplyFleetCommand { fleet });
    app
}

#[test]
fn wars_continue_after_loading() {
    let mut app = create_universe_at_war();
    let mut cases = HashSet::new();
    for i in 0..50 {
        run_ticks(&mut app, 1 + i * 7 % 30);
        let expected = create_snapshot(app.world_mut());
        let shipyard = &expected.stations[0];
        assert!(shipyard.damage.is_some_and(|x| x.shield == 0), "{i}");
        let site = shipyard.construction_site.as_ref();
        if site.is_some_and(|x| x.repairs.as_ref().is_some_and(|x| x.progress > 0.0)) {
            cases.insert("repairs of stations".to_string());
        }
        let is_ready = |x: &SimulationTimestamp| *x == SimulationTimestamp::MIN;
        if !shipyard.guns_ready_at.iter().all(is_ready) {
            cases.insert("turrets".to_string());
        }
        let modules = shipyard.shipyard_modules.iter().flat_map(|x| &x.modules);
        if modules.flat_map(|x| &x.active).any(|x| x.fleet.is_some()) {
            cases.insert("under construction".to_string());
        }
        for ship in &expected.ships {
            let mut add = |condition: bool, case: &str| {
                if condition {
                    cases.insert(case.to_string());
                }
            };
            add(ship.damage.is_some(), "damage");
            add(ship.retreat.is_some(), "retreat");
            let is_resupplying = |x: &RetreatSaveData| x.is_complete_resupply;
            add(
                ship.retreat.as_ref().is_some_and(is_resupplying),
                "resupply",
            );
            add(!ship.guns_ready_at.is_empty(), "cooldown");
            add(ship.behavior == ShipBehaviorSaveData::Guard, "guard");
            add(
                ship.behavior == ShipBehaviorSaveData::FleetReserve,
                "reserve",
            );
            if let ShipBehaviorSaveData::Fleet {
                is_with_fleet,
                is_replacement,
                ..
            } = ship.behavior
            {
                add(is_replacement, "replacement");
                add(is_with_fleet, "with fleet");
                add(!is_with_fleet, "away from fleet");
            }
            if let Some(task) = &ship.active_task {
                add(true, &task_name(&task.task));
            }
        }
        let actual = load(&mut app, expected.clone());
        assert_equal(expected, actual, &format!("iteration {i}"));
    }

    for case in [
        "Attack",
        "Repair",
        "away from fleet",
        "cooldown",
        "damage",
        "guard",
        "replacement",
        "reserve",
        "resupply",
        "retreat",
        "repairs of stations",
        "turrets",
        "under construction",
        "with fleet",
    ] {
        assert!(cases.contains(case), "{case} is missing: {cases:?}");
    }
    let ships = count::<With<Ship>>(&mut app);
    assert!((1..60).contains(&ships), "{ships} are left");
}

/// Everybody wants to claim the same sectors, and all of them arrive at the same time.
fn create_contested_universe() -> App {
    let mut universe = create_test_app();
    let factions: [_; 8] = std::array::from_fn(|_| PersistentFactionId::next());
    let sectors = [(0, 0), (1, 0), (0, 1)].map(|(x, y)| Hex::new(x, y));
    for (i, sector) in sectors.into_iter().enumerate() {
        let position = |x: f32, y: f32| LocalHexPosition::new(sector, Vec2::new(x, y));
        let next_sector = sectors[(i + 1) % sectors.len()];
        universe.gate_pairs.add(
            position(250.0, 0.0),
            LocalHexPosition::new(next_sector, Vec2::new(-250.0, 0.0)),
        );
        // Forges only work as soon as somebody has claimed the sector
        universe.sectors.add(sector).generator.suppliers = factions.to_vec();
        universe
            .stations
            .add(position(0.0, 150.0), "Trader", factions[i])
            .with_basic_modules()
            .with_sells(vec![ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID]);
        universe
            .stations
            .add(position(0.0, -150.0), "Forge", factions[i])
            .with_basic_modules()
            .with_production(
                2,
                REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                REFINED_METALS_RECIPE_T0_ID,
            );
        for faction in factions {
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                position(100.0, 0.0),
                0.0,
                "Ship",
                ShipBehaviorSaveData::AutoTrade,
                faction,
            );
        }
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: factions[0],
    });
    app
}

fn add_sector<'a>(
    universe: &'a mut TestApp,
    owner: PersistentFactionId,
    x: i32,
    upgrades: &[(&str, Option<ItemId>)],
    goods: &[(ItemId, u32)],
) -> &'a mut IndividualSectorBuilder {
    let sector = universe.sectors.add(Hex::new(x, 0));
    sector.with_owner(owner).with_energy_cells(1_000);
    for (name, ore) in upgrades {
        let id = GeneratorUpgradeId::from_name(name);
        sector.generator.upgrades.add(id, *ore);
    }
    sector.generator.goods.extend_from_slice(goods);
    sector
}

/// Generators have all kinds of upgrades. Some of them are running, and some of them are going to run out of goods.
fn create_universe_with_upgrades() -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app();
    let item = ItemId::from_name;

    let mut two_ores = asteroids();
    two_ores.asteroid_materials.push(COPPER_ORE_ITEM_ID);
    let copper = Some(COPPER_ORE_ITEM_ID);
    let upgrades = [
        ("rich_veins", None),
        ("transmutation", copper),
        ("transmutation", copper),
    ];
    let goods = [
        (item("machine_part_item"), 30),
        (item("lab_supplies_item"), 20),
        (item("fusion_core_item"), 4),
    ];
    add_sector(&mut universe, faction, 0, &upgrades, &goods).with_asteroids(two_ores);

    let goods = [
        (item("shield_emitter_item"), 5),
        (item("superconductor_item"), 50),
    ];
    add_sector(
        &mut universe,
        faction,
        2,
        &[("asteroid_deflector", None)],
        &goods,
    )
    .with_asteroids(asteroids());

    let planet = CelestialKindSaveData::Terrestrial {
        ores: vec![IRON_ORE_ITEM_ID],
    };
    let planet = SectorCelestialBuilder::new(planet, Vec2::new(210.0, 0.0));
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
        .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)));
    let upgrades = [
        ("orbital_lock", None),
        ("slipstream", None),
        ("docking_control", None),
    ];
    let goods = [
        (item("engine_part_item"), 5),
        (item("superconductor_item"), 2),
        (HYDROGEN_ITEM_ID, 40),
        (item("circuit_item"), 3),
    ];
    add_sector(&mut universe, faction, 4, &upgrades, &goods)
        .with_celestial(star)
        .with_celestial(planet);

    let position = |x: f32, y: f32| LocalHexPosition::new(Hex::new(4, 0), Vec2::new(x, y));
    for y in [-150.0, 150.0] {
        universe
            .stations
            .add(position(0.0, y), "Trader", faction)
            .with_basic_modules()
            .with_sells(vec![ENERGY_CELL_ITEM_ID])
            .with_buys(vec![ENERGY_CELL_ITEM_ID]);
    }
    for i in 0..10 {
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            position(100.0, i as f32 * 10.0),
            0.0,
            "Ship",
            ShipBehaviorSaveData::AutoTrade,
            faction,
        );
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    app
}

/// One gate for each behavior, and an invasion that's on its way to the only station.
fn create_universe_with_evil_gates() -> App {
    let [player, evil] = [(); 2].map(|_| PersistentFactionId::next());
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe
        .sectors
        .add(RIGHT_SECTOR)
        .with_owner(player)
        .with_energy_cells(100)
        .with_generator_at(Vec2::new(0.0, 300.0));
    let gate_pairs = &mut universe.gate_pairs;
    gate_pairs.add(left(400.0, 0.0), right(-400.0, 0.0));
    let stations = &mut universe.stations;
    let station = stations.add(right(0.0, 0.0), "Station", player);
    station.with_basic_modules();
    for (y, spawn_interval, behavior) in [
        (200.0, 1, EvilGateBehavior::Defend),
        (-200.0, 2, EvilGateBehavior::Attack),
    ] {
        universe.evil_gates.push(EvilGateSaveData {
            id: PersistentEvilGateId::next(),
            owner: evil,
            position: left(0.0, y),
            orbit: None,
            settings: EvilGateSettings {
                spawn_interval,
                behavior,
            },
            last_spawn: SimulationTimestamp::MIN,
            raiders: None,
        });
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction { faction_id: player });
    app.world_mut().resource_mut::<Wars>().start(player, evil);
    app.world_mut()
        .resource_scope(|world, mut templates: Mut<ShipConfigurationManifest>| {
            let hulls = world.resource::<ShipHullManifest>();
            templates.add_evil_ships(evil, hulls, world.resource::<ShipModuleManifest>());
        });
    run_ticks(&mut app, 100);
    let mut gates = app.world_mut().query_filtered::<Entity, With<EvilGate>>();
    let gate = gates.iter(app.world()).next().unwrap();
    app.world_mut()
        .write_message(LaunchInvasionCommand { gate });
    app
}

#[test]
fn evil_gates_are_restored() {
    let mut app = create_universe_with_evil_gates();
    for i in 0..20 {
        run_ticks(&mut app, 1 + i * 7 % 30);
        let expected = create_snapshot(app.world_mut());
        assert_eq!(2, expected.evil_gates.len());
        assert!(!expected.ships.is_empty());
        assert!(expected.evil_gates.iter().any(|x| x.raiders.is_some()));
        let actual = load(&mut app, expected.clone());
        assert_equal(expected, actual, &format!("iteration {i}"));
    }
}

/// A fleet is on its way, faster than its ships would be on their own.
fn create_universe_with_fast_fleet() -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app();
    let goods = [
        (ItemId::from_name("engine_part_item"), 50),
        (HYDROGEN_ITEM_ID, 200),
    ];
    let upgrades = [("slipstream", None); 3];
    add_sector(&mut universe, faction, 0, &upgrades, &goods).with_size(SectorSize::LARGEST);
    let position = |x: f32, y: f32| LocalHexPosition::new(Hex::new(0, 0), Vec2::new(x, y));
    for i in 0..3 {
        universe.ships.add(
            FIGHTER_SHIP_CONFIG_ID,
            position(-800.0, i as f32 * 20.0),
            0.0,
            format!("Fighter {i}"),
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    let world = app.world_mut();
    let fleet = world.resource_scope(|world, mut fleets: Mut<Fleets>| {
        let mut next_ids = world.resource_mut::<NextPersistentIds>();
        let id = fleets.create(faction, "Fleet".to_string(), &mut next_ids);
        let order = FleetOrder::Move(position(800.0, 0.0));
        let fleet = fleets.get_mut(id).unwrap();
        fleet.add_order(order, TaskInsertionMode::Append);
        id
    });
    for i in 0..3 {
        let ship = find_by_name(&mut app, &format!("Fighter {i}"));
        app.world_mut().write_message(ChangeRoleCommand {
            entity: ship.into(),
            role: ShipRole::Fleet(fleet),
            cancel_tasks: true,
        });
    }
    app
}

/// Without a deflector, asteroids hit several stations at once. All of them drop something.
fn create_universe_with_dangerous_asteroids() -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app();
    let rows = (0..6).map(|i| i as f32 * 100.0 - 250.0);
    let mut asteroids = asteroids();
    let template = asteroids.live_asteroids[0].clone();
    asteroids.live_asteroids = (rows.clone())
        .map(|y| AsteroidSaveData {
            id: PersistentAsteroidId::next(),
            position: Vec2::new(-100.0, y),
            velocity: Vec2::new(5.0, 0.0),
            lifetime: SimulationTimestamp::from(600_000),
            ..template.clone()
        })
        .collect();
    add_sector(&mut universe, faction, 0, &[], &[]).with_asteroids(asteroids);
    for y in rows {
        let position = LocalHexPosition::new(Hex::new(0, 0), Vec2::new(50.0, y));
        (universe
            .stations
            .add(position, format!("Outpost {y}"), faction))
        .with_basic_modules();
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    let world = app.world_mut();
    let mut stations = world.query_filtered::<Entity, With<Station>>();
    let stations: Vec<_> = stations.iter(world).collect();
    for station in stations {
        give(&mut app, station, IRON_ORE_ITEM_ID, 10);
    }
    app
}

/// Something always happens in multiple places at once, and there's always more than one way to do things.
fn create_symmetric_universe() -> App {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();

    // Both ways around the square have the same length
    let square = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| Hex::new(x, y));
    for (i, sector) in square.into_iter().enumerate() {
        let position = |x: f32, y: f32| LocalHexPosition::new(sector, Vec2::new(x, y));
        let next_sector = square[(i + 1) % square.len()];
        universe.gate_pairs.add(
            position(250.0, 0.0),
            LocalHexPosition::new(next_sector, Vec2::new(-250.0, 0.0)),
        );
        let sector = universe.sectors.add(sector);
        sector.with_asteroids(asteroids()).with_owner(faction);

        let trader = universe
            .stations
            .add(position(0.0, 150.0), "Trader", faction)
            .with_basic_modules();
        // Neighbors never have anything to offer to each other
        if i % 2 == 0 {
            trader
                .with_sells(vec![SILICA_ITEM_ID])
                .with_buys(vec![IRON_ORE_ITEM_ID]);
        } else {
            trader
                .with_sells(vec![REFINED_METALS_ITEM_ID])
                .with_buys(vec![WAFER_ITEM_ID]);
        }

        universe
            .stations
            .add(position(0.0, -150.0), "Shipyard", faction)
            .with_basic_modules()
            .with_shipyard(1, SHIPYARD_MODULE_T0_ID)
            .with_ship_order(MOCK_TRANSPORT_SHIP_CONFIG_ID.id, 1)
            .with_ship_order(MOCK_MINING_SHIP_CONFIG_ID.id, 1)
            .with_ship_order(MOCK_CONSTRUCTION_SHIP_CONFIG_ID.id, 1);

        for x in [-100.0, 100.0] {
            universe
                .stations
                .add(position(x, 0.0), "Construction Site", faction)
                .with_construction_site(vec![ConstructableModuleId::ProductionModule(
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                )]);
        }
        for _ in 0..10 {
            for (config, behavior) in [
                (
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    ShipBehaviorSaveData::AutoTrade,
                ),
                (
                    MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
                    ShipBehaviorSaveData::AutoConstruct,
                ),
                (
                    MOCK_MINING_SHIP_CONFIG_ID,
                    ShipBehaviorSaveData::AutoMine {
                        mined_ore: IRON_ORE_ITEM_ID,
                        state: AutoMineStateSaveData::Mining,
                    },
                ),
            ] {
                universe.add_ship(config, position(0.0, 0.0), "Ship", behavior);
            }
        }
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    app
}

/// Random enough to turn everything upside down, but still the same during every test run.
fn shuffle(entities: &mut [Entity]) {
    entities.sort_by_key(|x| x.index_u32().wrapping_mul(2654435761));
}

/// Entities are recycled in the order in which they have been despawned, so whatever is spawned next ends up somewhere else.
fn shuffle_unused_entities(world: &mut World) {
    let mut entities: Vec<_> = (0..3000).map(|_| world.spawn_empty().id()).collect();
    shuffle(&mut entities);
    for entity in entities {
        world.despawn(entity);
    }
}

/// Queries return entities in the order in which they've received their current set of components.
/// In a universe that has been running for a while, that's something else than right after loading it.
fn shuffle_query_order(world: &mut World) {
    #[derive(Component)]
    struct Shuffled;

    let mut entities: Vec<_> = world
        .query_filtered::<Entity, With<SectorPosition>>()
        .iter(world)
        .collect();
    entities.extend(world.query_filtered::<Entity, With<Sector>>().iter(world));
    shuffle(&mut entities);
    for entity in entities {
        world.entity_mut(entity).insert(Shuffled);
    }
}

/// Everyone who loads the same save file should end up with the same universe, no matter what they've been doing before.
/// Otherwise, multiplayer sessions would fall apart, and it would be impossible to reproduce any bugs.
///
/// That includes whoever has created the save file, and just keeps on playing.
#[rstest]
#[case::busy(create_busy_universe)]
#[case::symmetric(create_symmetric_universe)]
#[case::contested(create_contested_universe)]
#[case::followers(create_universe_with_followers)]
#[case::new_roles(create_universe_with_new_roles)]
#[case::war(create_universe_at_war)]
#[case::upgrades(create_universe_with_upgrades)]
#[case::evil_gates(create_universe_with_evil_gates)]
#[case::dangerous_asteroids(create_universe_with_dangerous_asteroids)]
fn copies_of_a_universe_stay_the_same(#[case] create_universe: fn() -> App) {
    let mut original = create_universe();
    run_ticks(&mut original, 100);
    assert_copies_stay_the_same(original);
}

/// Their bonus isn't part of the save file, but nobody slows down because of that.
#[test]
fn copies_of_a_fast_fleet_stay_the_same() {
    let mut original = create_universe_with_fast_fleet();
    run_until(&mut original, 200, "the fleet to be fast", |app| {
        let ship = find_by_name(app, "Fighter 0");
        let config = get::<Ship>(app, ship).config_id();
        let manifest = app.world().resource::<ShipConfigurationManifest>();
        let config = manifest.get_by_id(&config).unwrap();
        let max_speed = Engine::from(&config.computed_stats.engine_with_load(0)).max_speed;
        get::<ShipVelocity>(app, ship).forward > max_speed + 20.0
    });
    assert_copies_stay_the_same(original);
}

fn assert_copies_stay_the_same(mut original: App) {
    let snapshot = create_snapshot(original.world_mut());

    let mut copy = create_busy_universe();
    shuffle_unused_entities(copy.world_mut());
    load(&mut copy, snapshot);
    shuffle_query_order(copy.world_mut());

    // The first tick happens right after loading
    run_ticks(&mut original, 1);

    for i in 0..=30 {
        let [first, second] = [&mut original, &mut copy].map(|x| create_snapshot(x.world_mut()));
        assert_equal(first, second, &format!("tick {}", i * 50));
        run_ticks(&mut original, 50);
        run_ticks(&mut copy, 50);
    }
}

/// A random map without any stations. Some miners are already on their way to the closest asteroids.
fn create_growing_universe() -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app().with_random_map(42, faction);
    // New sectors would be different if these got lost
    let mut settings = MapSettings {
        belt_frequency: BeltFrequency(Percentage(60)),
        gate_frequency: GateFrequency(Percentage(70)),
        gate_cost: Percentage(37),
        ..Default::default()
    };
    settings.sectors.empty = 5;
    let ore = OreSettings {
        frequency: Percentage(300),
        density: Percentage(120),
        richness: Percentage(80),
    };
    settings.ores.insert(IRON_ORE_ITEM_ID, ore);
    universe.insert_resource(settings);
    for i in 0..5 {
        universe.ships.add(
            MOCK_MINING_SHIP_CONFIG_ID,
            left(i as f32 * 10.0, 100.0),
            0.0,
            format!("Miner {i}"),
            ShipBehaviorSaveData::AutoMine {
                mined_ore: IRON_ORE_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
            faction,
        );
    }
    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    app
}

fn open_unexplored_gate(app: &mut App) {
    let snapshot = create_snapshot(app.world_mut());
    let id = snapshot.unexplored_gates[0].gate.id;
    let gate = *app.world().resource::<GateIdMap>().get_entity(&id).unwrap();
    let faction = snapshot.session.local_player_faction.unwrap();
    app.world_mut()
        .write_message(OpenGateCommand { gate, faction });
}

/// New sectors don't have any save data yet, so everyone has to come up with the same ones on their own.
#[test]
fn copies_of_a_universe_grow_in_the_same_way() {
    let mut original = create_growing_universe();
    run_ticks(&mut original, 100);
    let mut copy = create_busy_universe();

    for i in 0..5 {
        shuffle_unused_entities(copy.world_mut());
        let snapshot = create_snapshot(original.world_mut());
        let sectors = snapshot.sectors.len();
        let restored = load(&mut copy, snapshot.clone());
        assert_equal(snapshot, restored, &format!("{i} new sectors"));
        shuffle_query_order(copy.world_mut());
        // The first tick happens right after loading
        run_ticks(&mut original, 1);

        for app in [&mut original, &mut copy] {
            open_unexplored_gate(app);
            run_ticks(app, 1);
        }
        for ticks in [1, 100] {
            let [first, second] =
                [&mut original, &mut copy].map(|x| create_snapshot(x.world_mut()));
            assert!(first.sectors.len() > sectors);
            assert_equal(
                first,
                second,
                &format!("{ticks} ticks after opening gate {i}"),
            );
            run_ticks(&mut original, ticks);
            run_ticks(&mut copy, ticks);
        }
    }
}

#[test]
fn contested_sectors_are_claimed_by_a_single_faction() {
    let mut app = create_contested_universe();
    run_ticks(&mut app, 100);
    let owners = |app: &mut App| {
        let snapshot = create_snapshot(app.world_mut());
        let sectors = snapshot.sectors.into_iter();
        sectors.map(|x| x.owner).collect::<Vec<_>>()
    };
    assert_eq!(vec![None; 3], owners(&mut app));
    // That's while the copies are compared to each other
    run_ticks(&mut app, 1400);
    assert!(owners(&mut app).iter().all(|x| x.is_some()));
}

/// Faster computers load more things during every frame, which must not make any difference.
#[test]
fn loading_speed_does_not_change_the_universe() {
    let mut original = create_busy_universe();
    run_ticks(&mut original, 100);
    let snapshot = create_snapshot(original.world_mut());
    let count_entries = |x: &UniverseSaveData| {
        x.sectors.len() + x.gate_pairs.len() + x.stations.len() + x.ships.len()
    };
    let entries = count_entries(&snapshot);

    let load_with_budget = |budget: Duration, min_step_duration: Duration| {
        let mut app = create_busy_universe();
        app.insert_resource(LoadingBudget(budget));
        app.insert_resource(MinStepDuration(min_step_duration));
        load_universe(app.world_mut(), snapshot.clone());

        let mut frames = 0;
        while !is_in_game(&app) || frames == 0 {
            app.update();
            frames += 1;
        }
        (app, frames)
    };
    let (mut slow, slow_frames) = load_with_budget(Duration::ZERO, Duration::ZERO);
    let (mut fast, fast_frames) = load_with_budget(Duration::MAX, Duration::ZERO);
    assert!(slow_frames > entries, "{slow_frames}");
    assert!(fast_frames <= 12, "{fast_frames}");

    let start = Instant::now();
    let step = Duration::from_millis(20);
    let (mut delayed, _) = load_with_budget(Duration::MAX, step);
    assert!(start.elapsed() >= 7 * step);

    // Steps may end while we are still spawning things
    for microseconds in 1..=20 {
        let step = Duration::from_micros(microseconds * 100);
        let (mut app, _) = load_with_budget(Duration::MAX, step);
        let loaded = create_snapshot(app.world_mut());
        assert_eq!(entries, count_entries(&loaded), "{step:?}");
    }

    for i in 0..=5 {
        let [slow_data, fast_data, delayed_data] =
            [&mut slow, &mut fast, &mut delayed].map(|x| create_snapshot(x.world_mut()));
        assert_equal(slow_data, fast_data.clone(), &format!("tick {}", i * 50));
        assert_equal(
            delayed_data,
            fast_data,
            &format!("tick {}, delayed", i * 50),
        );
        for app in [&mut slow, &mut fast, &mut delayed] {
            run_ticks(app, 50);
        }
    }
}

/// These aren't part of the save data, as they depend on the modules of a station.
#[test]
fn storage_and_docking_capacities_are_restored() {
    let mut app = create_busy_universe();
    let capacities = |app: &mut App| {
        let station = find_by_name(app, "Shipyard");
        let bay = get::<DockingBay>(app, station);
        (
            get::<Inventory>(app, station).capacity(),
            bay.capacity,
            bay.simultaneous_inbound_and_outbound_capacity,
        )
    };
    let expected = (2 * 25_000, 3 * 10, 3 * 2);
    assert_eq!(expected, capacities(&mut app));

    let data = create_snapshot(app.world_mut());
    load(&mut app, data);
    assert_eq!(expected, capacities(&mut app));

    let outpost = find_by_name(&mut app, "Outpost");
    assert!(app.world().get::<DockingBay>(outpost).is_none());
    assert_eq!(0, get::<Inventory>(&app, outpost).capacity());
}

/// Signals are sent during one tick and received in the next one.
/// Ships would wait for them until the end of time if they'd get lost in between.
#[test]
fn ships_do_not_miss_their_signals() {
    let mut app = create_busy_universe();
    let mut cases = HashSet::new();
    let mut resent_signals = 0;

    // The first ships arrive at the gas giant right away, and at the stations shortly afterwards.
    for i in 0..400 {
        run_ticks(&mut app, 1);
        let expected = create_snapshot(app.world_mut());
        collect_encountered_cases(&expected, &mut cases);
        resent_signals += ships_with_pending_signals(&expected);
        let actual = load(&mut app, expected.clone());
        assert_equal(expected, actual, &format!("tick {i}"));
    }
    assert!(cases.contains("ship waiting at a gas giant"), "{cases:?}");
    assert!(cases.contains("dock queue"), "{cases:?}");
    assert!(resent_signals > 0);

    // There might be new signals every tick, but nobody should have to wait for them.
    run_until(&mut app, 100, "all signals to be received", |app| {
        ships_with_pending_signals(&create_snapshot(app.world_mut())) == 0
    });
}

/// The amount of ships which are waiting for a signal, even though it's already their turn.
fn ships_with_pending_signals(data: &UniverseSaveData) -> usize {
    let docking_bays = data
        .stations
        .iter()
        .map(|x| &x.docking_bay)
        .flat_map(|x| x.dock_queue.iter().chain(&x.undock_queue));
    let gas_giants = data
        .sectors
        .iter()
        .flat_map(|x| &x.features.celestials)
        .flat_map(|x| &x.celestials)
        .flat_map(|x| &x.interaction_queue.waiting);
    let waiting_ships: HashSet<_> = docking_bays.chain(gas_giants).collect();

    data.ships
        .iter()
        .filter(|x| {
            let active_task = x.active_task.as_ref().map(|x| &x.task);
            matches!(active_task, Some(TaskSaveData::AwaitingSignal { .. }))
        })
        .filter(|x| !waiting_ships.contains(&x.id))
        .count()
}

/// These depend on the player, so ships would never do that on their own.
#[test]
fn commands_of_the_player_are_restored() {
    let mut app = create_busy_universe();
    let ship = find_by_name(&mut app, "Idler");
    let left_sector = find_sector(&mut app, LEFT_SECTOR);
    let right_sector = find_sector(&mut app, RIGHT_SECTOR);
    let station = find_by_name(&mut app, "Trader");

    use TaskInsertionMode::Append;
    let target = move_to(right_sector, Vec2::new(100.0, -150.0));
    command(&mut app, ship, target, Append);
    let to_other_sector = MoveToSector {
        sector: left_sector.into(),
    };
    command(&mut app, ship, to_other_sector, Append);
    let target = move_to(left_sector, Vec2::new(20.0, -200.0));
    command(&mut app, ship, target, Append);
    let dock = DockAtEntity {
        target: TypedEntity::Station(station.into()),
    };
    command(&mut app, ship, dock, Append);
    // The ship has to land at the spaceport of the colony for this
    let steel_beam = ItemId::from_name("steel_beam_item");
    let colony = find_by_name(&mut app, "Colony");
    let site = get::<Station>(&app, colony).construction_site.unwrap();
    give(&mut app, ship, steel_beam, 5);
    let sale = ExchangeWares::new(site.into(), ExchangeWareData::Sell(steel_beam, 5));
    command(&mut app, ship, sale, Append);
    run_ticks(&mut app, 1);

    let snapshot = create_snapshot(app.world_mut());
    let idler = snapshot.ships.iter().find(|x| x.name == "Idler").unwrap();
    assert!(matches!(
        idler.active_task.as_ref().map(|x| &x.task),
        Some(TaskSaveData::MoveToPosition { .. })
    ));
    assert!(idler.queued_tasks.len() >= 3, "{:?}", idler.queued_tasks);

    let actual = load(&mut app, snapshot.clone());
    assert_equal(snapshot, actual, "player commands");

    let ship = find_by_name(&mut app, "Idler");
    run_until(&mut app, 5000, "everything to be done", |app| {
        is_idle(app, ship)
    });
    let colony = find_by_name(&mut app, "Colony");
    assert_eq!(colony, Entity::from(get::<IsDocked>(&app, ship).at));
    let site = get::<Station>(&app, colony).construction_site.unwrap();
    assert_eq!(5, stored(&app, site.into(), steel_beam));
}

/// Things might be destroyed whilst ships are still on their way towards them.
#[test]
fn ships_with_destroyed_targets_can_be_saved() {
    let mut app = create_busy_universe();
    run_ticks(&mut app, 400);
    for name in ["Trader", "Forge"] {
        let station = find_by_name(&mut app, name);
        if let Some(site) = get::<Station>(&app, station).construction_site {
            app.world_mut().entity_mut(Entity::from(site)).despawn();
            app.world_mut()
                .resource_mut::<common::types::entity_id_map::ConstructionSiteIdMap>()
                .remove_by_entity(&site);
        }
        app.world_mut().entity_mut(station).despawn();
        app.world_mut()
            .resource_mut::<common::types::entity_id_map::StationIdMap>()
            .remove_by_entity(&station.into());
    }

    let snapshot = create_snapshot(app.world_mut());
    let actual = load(&mut app, snapshot.clone());
    assert_equal(snapshot, actual, "destroyed stations");
    run_ticks(&mut app, 500);
}

/// Prices and storage limits of manual orders can be changed, and there's no way to derive them from anything else.
#[test]
fn manual_orders_are_restored() {
    let mut app = create_busy_universe();
    let mut snapshot = create_snapshot(app.world_mut());

    let trader = snapshot
        .stations
        .iter_mut()
        .find(|x| x.name == "Trader")
        .unwrap();
    let buys = &mut trader.buy_orders.as_mut().unwrap().orders;
    assert_eq!(2, buys.len());
    buys[0].buy_up_to = Some(42);
    buys[1].price_setting = Some(PriceSetting::Fixed(1337));
    let sells = &mut trader.sell_orders.as_mut().unwrap().orders;
    assert_eq!(3, sells.len());
    sells[2].keep_at_least = Some(43);

    let actual = load(&mut app, snapshot.clone());
    assert_equal(snapshot, actual, "manual orders");
}

/// Every production run turns 5 ore into 13 metals, so this has to remain constant.
fn total_iron_value(app: &mut App) -> u32 {
    let running_recipes: usize = app
        .world_mut()
        .query::<&ProductionFacility>()
        .iter(app.world())
        .flat_map(|x| x.modules.values())
        .map(|x| x.running_recipes.len())
        .sum();

    total_stored(app, IRON_ORE_ITEM_ID) * 13
        + total_stored(app, REFINED_METALS_ITEM_ID) * 5
        + running_recipes as u32 * 5 * 13
}

#[test]
fn the_economy_keeps_running_after_loading() {
    const SHIPS: usize = 20;
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    universe
        .gate_pairs
        .add(left(250.0, 0.0), right(-250.0, 0.0));
    let faction = PersistentFactionId::next();
    universe
        .stations
        .add(left(0.0, 150.0), "Mine", faction)
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    universe
        .stations
        .add(right(0.0, 150.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );
    universe
        .stations
        .add(left(0.0, -150.0), "Consumer", faction)
        .with_basic_modules()
        .with_buys(vec![REFINED_METALS_ITEM_ID]);
    for i in 0..SHIPS {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(i as f32 * 10.0, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::AutoTrade,
        );
    }

    let mut app = universe.build();
    let expected = total_iron_value(&mut app);
    let consumer = find_by_name(&mut app, "Consumer");
    let stock_before = stored(&app, consumer, REFINED_METALS_ITEM_ID);

    for _ in 0..100 {
        run_ticks(&mut app, 37);
        let snapshot = create_snapshot(app.world_mut());
        load(&mut app, snapshot);
        assert_eq!(expected, total_iron_value(&mut app));
    }

    let consumer = find_by_name(&mut app, "Consumer");
    assert!(stored(&app, consumer, REFINED_METALS_ITEM_ID) > stock_before);

    // Nothing may be left behind once all ships are done
    for mut behavior in app
        .world_mut()
        .query::<&mut common::components::ship_behavior::ShipBehavior<
            common::types::ship_behaviors::AutoTradeBehavior,
        >>()
        .iter_mut(app.world_mut())
    {
        behavior.next_idle_update = SimulationTimestamp::from(u64::MAX);
    }
    let ships: Vec<_> = (0..SHIPS)
        .map(|i| find_by_name(&mut app, &format!("Ship {i}")))
        .collect();
    run_until(&mut app, 10_000, "all ships to be done", |app| {
        ships.iter().all(|x| is_idle(app, *x))
    });
    for item in [IRON_ORE_ITEM_ID, REFINED_METALS_ITEM_ID] {
        assert_eq!(0, total_planned(&mut app, item));
    }
    for bay in app.world_mut().query::<&DockingBay>().iter(app.world()) {
        assert_eq!(0, bay.dock_queue().count() + bay.undock_queue().count());
        assert!(bay.inbound_ships().is_empty() && bay.outbound_ships().is_empty());
    }
    assert!(count::<bevy::prelude::With<Inventory>>(&mut app) >= SHIPS + 3);
}

/// Will be deleted as soon as the test is done.
struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str) -> Self {
        let directory = format!("rusty_space_{name}_{}", std::process::id());
        Self(std::env::temp_dir().join(directory).join("save.ron"))
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn status(app: &App) -> &SaveFileStatus {
    app.world().resource::<SaveFileStatus>()
}

fn wait_until_idle(app: &mut App) {
    // The simulation keeps on running, so it's impossible to know how many ticks this will take.
    let start = std::time::Instant::now();
    while status(app).is_busy() {
        assert!(start.elapsed().as_secs() < 60, "That's taking way too long");
        app.update();
    }
}

#[test]
fn universes_are_saved_and_loaded_in_the_background() {
    let file = TestFile::new("background");
    let mut app = create_busy_universe();
    run_ticks(&mut app, 500);

    app.world_mut()
        .write_message(SaveFileCommand::Save(file.0.clone()));
    app.update();
    let expected = create_snapshot(app.world_mut());
    assert!(!matches!(status(&app), SaveFileStatus::Idle));
    wait_until_idle(&mut app);
    assert!(matches!(status(&app), SaveFileStatus::Saved { .. }));

    run_ticks(&mut app, 100);
    app.world_mut().remove_resource::<SnapshotAfterLoading>();
    app.world_mut()
        .write_message(SaveFileCommand::Load(file.0.clone()));
    app.update();
    wait_until_idle(&mut app);
    assert!(matches!(status(&app), SaveFileStatus::Loaded));

    let actual = wait_for_loaded_universe(&mut app);
    assert_equal(expected, actual, "save file");
}

#[test]
fn there_is_nothing_left_within_the_main_menu() {
    let file = TestFile::new("main_menu");
    let mut app = create_busy_universe();
    run_ticks(&mut app, 500);
    let expected = create_snapshot(app.world_mut());
    leave_universe(&mut app);

    // This would be an empty universe
    let command = SaveFileCommand::Save(file.0.clone());
    app.world_mut().write_message(command);
    app.update();
    assert!(matches!(status(&app), SaveFileStatus::Idle));
    assert_eq!(0, count::<With<Ship>>(&mut app));
    assert_eq!(0, count::<With<Sector>>(&mut app));

    persistence::save_file::write(&file.0, &expected).unwrap();
    app.world_mut().remove_resource::<SnapshotAfterLoading>();
    let command = SaveFileCommand::Load(file.0.clone());
    app.world_mut().write_message(command);
    app.update();
    wait_until_idle(&mut app);
    let actual = wait_for_loaded_universe(&mut app);
    assert_equal(expected, actual, "from within the main menu");
}

/// Players who leave get to know how much of their progress would be lost.
#[test]
fn the_time_of_the_last_save_is_remembered() {
    let file = TestFile::new("saved_until");
    let mut app = create_busy_universe();
    let saved_until = |app: &App| app.world().resource::<SavedUntil>().0;
    let now = |app: &App| app.world().resource::<SimulationTime>().total();
    assert_eq!(None, saved_until(&app));

    run_ticks(&mut app, 10);
    let command = SaveFileCommand::Save(file.0.clone());
    app.world_mut().write_message(command);
    app.update();
    let saved_at = now(&app);
    wait_until_idle(&mut app);
    run_ticks(&mut app, 50);
    assert_eq!(Some(saved_at), saved_until(&app));

    // Nobody has ever saved this one
    let other = create_snapshot(app.world_mut());
    load(&mut app, other);
    assert_eq!(None, saved_until(&app));

    let command = SaveFileCommand::Load(file.0.clone());
    app.world_mut().write_message(command);
    app.update();
    wait_until_idle(&mut app);
    assert_eq!(Some(saved_at), saved_until(&app));
}

#[test]
fn failing_to_load_a_file_does_not_affect_the_current_universe() {
    let file = TestFile::new("missing");
    let mut app = create_busy_universe();
    app.world_mut()
        .write_message(SaveFileCommand::Load(file.0.clone()));
    app.update();
    wait_until_idle(&mut app);

    assert!(matches!(status(&app), SaveFileStatus::Failed(_)));
    let tick = app.world().resource::<SimulationTime>().tick();
    run_ticks(&mut app, 10);
    assert!(is_in_game(&app));
    assert_eq!(tick + 10, app.world().resource::<SimulationTime>().tick());
}

#[test]
fn closing_the_game_waits_for_the_file_to_be_written() {
    let file = TestFile::new("exit");
    let mut app = create_busy_universe();
    app.world_mut()
        .write_message(SaveFileCommand::Save(file.0.clone()));
    app.world_mut().write_message(AppExit::Success);
    app.update();

    assert!(matches!(status(&app), SaveFileStatus::Saved { .. }));
    assert!(persistence::save_file::read(&file.0).is_ok());
}
