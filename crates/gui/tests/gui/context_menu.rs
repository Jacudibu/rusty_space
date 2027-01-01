//! The menu that opens when the player right-clicks on the map.

use crate::*;
use bevy::platform::collections::HashSet;
use common::commands::TaskInsertionMode;
use common::components::celestials::{Celestial, GasGiant};
use common::components::{Asteroid, CargoCrate, ConstructionSite, Gate, Owner, Wreck};
use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
use common::session_data::{ShipConfigId, Wars};
use common::types::entity_id_map::GeneratorIdMap;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{PersistentEntityId, PersistentShipId};
use economy::ExchangeWareData;
use game_data::{
    ENERGY_CELL_ITEM_ID as ENERGY_CELLS, HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID as IRON,
    RECYCLING_MODULE_T1_ID, SILICA_ITEM_ID as SILICA,
};
use hexx::Hex;
use persistence::data::CelestialKindSaveData;
use player_commands::{RequestedTask, Waypoint};
use player_input::{ContextMenu, OpenedContextMenu};
use test_utils::test_app::{FIGHTER_SHIP_CONFIG_ID, TUG_SHIP_CONFIG_ID};
use universe_builder::celestial_builder::SectorCelestialBuilder;

const EVERYONE: [&str; 4] = ["Our Ship", "Our Miner", "Our Harvester", "Our Builder"];
/// What [EVERYONE] looks like.
const SHIP_CONFIGS: [ShipConfigId; 4] = [
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
    MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_HARVESTING_SHIP_CONFIG_ID,
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
];
const ASTEROID: &str = "Iron Asteroid";
const GAS_GIANT: &str = "Gas Giant";
const GATE: &str = "Gate [0,0] -> [1,0]";
const CLOSED_GATE: &str = "Gate [0,0] -> [0,5]";
/// There's no way to get there, because its only gate is closed.
const ISOLATED_SECTOR: Hex = Hex::new(0, 5);

/// We have a ship of every kind, and there's something to do for each of them.
fn create_universe() -> App {
    let expand_our_station = |station: &mut IndividualStationBuilder| {
        if station.name == "Our Station" {
            let module = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
            station.with_construction_site(vec![module]);
        }
    };
    create_app_with(expand_our_station, |universe, player| {
        let gas_giant = CelestialKindSaveData::GasGiant {
            // There's only a single gas so far
            resources: vec![HYDROGEN, SILICA],
        };
        let mut gas_giant = SectorCelestialBuilder::new(gas_giant, Vec2::ZERO);
        gas_giant.name = GAS_GIANT.to_string();
        universe
            .sectors
            .add(RIGHT_SECTOR)
            .with_asteroids(stationary_iron_asteroid(100, Vec2::new(0.0, 200.0)))
            .with_celestial(gas_giant);
        universe
            .gate_pairs
            .add(left(300.0, 0.0), right(-300.0, 0.0));
        universe.sectors.add(ISOLATED_SECTOR);
        let isolated = LocalHexPosition::new(ISOLATED_SECTOR, Vec2::ZERO);
        let gate_pairs = &mut universe.gate_pairs;
        gate_pairs.add_closed(left(-300.0, 0.0), isolated, [(IRON, 10)]);
        for (index, name) in EVERYONE.into_iter().enumerate().skip(1) {
            universe.ships.add(
                SHIP_CONFIGS[index],
                left(100.0 + 20.0 * index as f32, 100.0),
                0.0,
                name,
                ShipBehaviorSaveData::HoldPosition,
                player,
            );
        }
    })
}

fn id_of(app: &mut App, ship: &str) -> PersistentShipId {
    let ship = find_by_name(app, ship);
    get::<Ship>(app, ship).id()
}

/// Right in the middle of the screen, so there's nothing else in the way.
fn open_menu_with(
    app: &mut App,
    target: Option<&str>,
    change: impl FnOnce(&mut OpenedContextMenu),
) {
    let mut menu = OpenedContextMenu {
        screen_position: Vec2::new(800.0, 300.0),
        position: Some(left(10.0, 20.0)),
        target: target.map(|x| find_by_name(app, x)),
        waypoints: HashSet::default(),
    };
    change(&mut menu);
    app.world_mut().resource_mut::<ContextMenu>().open(menu);
    run_ticks(app, 5);
}

/// Usually, a right click takes care of that. The target is None if there's nothing but empty space.
fn open_menu(app: &mut App, target: Option<&str>) {
    open_menu_with(app, target, |_| {});
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ContextMenu>().opened().is_some()
}

/// Returns everything that's inside the menu. It's in front of all windows, so that's also what gets drawn last.
fn visible_entries<'a>(app: &'a App, name: &str) -> Vec<&'a str> {
    let mut text = visible_text(app);
    text.retain(|x| !x.is_empty());
    let index = text.iter().rposition(|x| *x == name);
    let index = index.unwrap_or_else(|| panic!("{name} isn't visible: {text:#?}"));
    text[index + 1..].to_vec()
}

#[rstest]
#[case::empty_space(None, "Sector [0,0]", &["Move There"])]
#[case::asteroid(Some(ASTEROID), ASTEROID, &["Move There", "Mine Asteroid (1 of 4 ships)"])]
#[case::gas_giant(
    Some(GAS_GIANT),
    GAS_GIANT,
    &["Move There", "Harvest Hydrogen (1 of 4 ships)", "Harvest Silica (1 of 4 ships)"]
)]
#[case::gate(Some(GATE), GATE, &["Move There", "Travel to [1,0]"])]
#[case::ship(Some("Their Ship"), "Their Ship", &["Move There", "Follow Target"])]
#[case::selected_ship(
    Some("Our Miner"),
    "Our Miner",
    &["Move There", "Follow Target (3 of 4 ships)", "Exchange Goods", "⏵"]
)]
#[case::our_station(
    Some("Our Station"),
    "Our Station",
    &["Move There", "Dock", "Construct (1 of 4 ships)", "Exchange Goods", "⏵", "Assign Ships", "⏵"]
)]
#[case::their_station(Some("Their Station"), "Their Station", &["Move There", "Dock"])]
fn every_target_has_its_own_orders(
    #[case] target: Option<&str>,
    #[case] name: &str,
    #[case] expected: &[&str],
) {
    let mut app = create_universe();
    for ship in EVERYONE {
        select(&mut app, ship);
    }
    open_menu(&mut app, target);
    assert_eq!(expected, visible_entries(&app, name));
}

#[test]
fn enemies_can_be_attacked() {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            for (name, y) in [("Our Fighter", 0.0), ("Our Other Fighter", 20.0)] {
                universe.ships.add(
                    FIGHTER_SHIP_CONFIG_ID,
                    left(150.0, y),
                    0.0,
                    name,
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    );
    let [us, them] = ["Our Fighter", "Their Ship"].map(|x| find_by_name(&mut app, x));
    for ship in ["Our Fighter", "Our Other Fighter", "Our Ship"] {
        select(&mut app, ship);
    }
    open_menu(&mut app, Some("Their Ship"));
    let peaceful = ["Move There", "Follow Target"];
    assert_eq!(peaceful[..], visible_entries(&app, "Their Ship"));

    let factions = [us, them].map(|x| get::<Owner>(&app, x).faction_id);
    let mut wars = app.world_mut().resource_mut::<Wars>();
    wars.start(factions[0], factions[1]);
    open_menu(&mut app, Some("Their Ship"));
    let entries = visible_entries(&app, "Their Ship");
    let attack = "Attack Target (2 of 3 ships)";
    assert_eq!(["Move There", attack, "Follow Target"][..], entries);

    open_menu(&mut app, Some("Their Station"));
    let entries = visible_entries(&app, "Their Station");
    assert_eq!(["Move There", attack, "Dock"][..], entries);
    open_menu(&mut app, Some("Their Ship"));

    let ships = ["Our Fighter", "Our Other Fighter"].map(|x| id_of(&mut app, x));
    let target = id_of(&mut app, "Their Ship");
    click(&mut app, attack);
    let commands = take_commands(&mut app);
    let [
        PlayerCommand::GiveTask {
            ships: ordered,
            task,
            ..
        },
    ] = &commands[..]
    else {
        panic!("{commands:?}");
    };
    assert_eq!(
        &RequestedTask::Attack {
            target: target.into()
        },
        task
    );
    let ordered: HashSet<_> = ordered.iter().copied().collect();
    assert_eq!(HashSet::from_iter(ships), ordered);
}

#[test]
fn damaged_ships_can_be_repaired_at_our_shipyards() {
    let mut app = create_app_with_shipyards(&[]);
    let [ship, shipyard, sector] = [
        select(&mut app, "Our Ship"),
        find_by_name(&mut app, "Our Station"),
        find_sector(&mut app, LEFT_SECTOR),
    ];
    let owner = Owner {
        faction_id: get::<Owner>(&app, ship).faction_id,
    };
    app.world_mut().entity_mut(sector).insert(owner);
    let orders = |app: &mut App| {
        open_menu(app, Some("Our Station"));
        let entries = visible_entries(app, "Our Station");
        entries
            .into_iter()
            .take(3)
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert!(!orders(&mut app).contains(&"Repair".to_string()));

    let health = get::<Health>(&app, ship).clone();
    let half = health.max_hull() / 2;
    let health = health.with_damage(half, 0, SimulationTimestamp::from(0));
    app.world_mut().entity_mut(ship).insert(health);
    assert_eq!(["Move There", "Dock", "Repair"][..], orders(&mut app));

    click(&mut app, "Repair");
    let expected = PlayerCommand::GiveTask {
        ships: vec![id_of(&mut app, "Our Ship")],
        task: RequestedTask::Repair {
            target: get::<Station>(&app, shipyard).id,
        },
        insertion_mode: TaskInsertionMode::Append,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}

/// Everyone clicks on the planet, but that's where its colony is.
#[rstest]
#[case::new_colony(true, "Construct (1 of 2 ships)")]
#[case::finished_colony(false, "Dock")]
fn colonies_are_part_of_their_planet(#[case] is_new: bool, #[case] expected: &str) {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            let kind = CelestialKindSaveData::Terrestrial { ores: Vec::new() };
            let mut planet = SectorCelestialBuilder::new(kind, Vec2::new(200.0, 0.0));
            planet.name = "Planet".to_string();
            let id = planet.id;
            let sector = universe.sectors.add(RIGHT_SECTOR).with_owner(player);
            sector.with_celestial(planet);
            let colony = universe.stations.add(right(200.0, 0.0), "Colony", player);
            match is_new {
                true => colony.with_new_colony(id),
                false => colony.with_colony(id),
            };
            universe
                .gate_pairs
                .add(left(300.0, 0.0), right(-300.0, 0.0));
            universe.ships.add(
                MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
                left(100.0, 100.0),
                0.0,
                "Our Builder",
                ShipBehaviorSaveData::HoldPosition,
                player,
            );
        },
    );
    for ship in ["Our Ship", "Our Builder"] {
        select(&mut app, ship);
    }
    open_menu(&mut app, Some("Planet"));
    let expected = [
        "Move There",
        expected,
        "Exchange Goods",
        "⏵",
        "Assign Ships",
        "⏵",
    ];
    assert_eq!(expected.as_slice(), visible_entries(&app, "Planet"));
}

#[test]
fn enemy_planets_can_be_bombarded() {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            let kind = CelestialKindSaveData::Terrestrial { ores: Vec::new() };
            let mut planet = SectorCelestialBuilder::new(kind, Vec2::new(200.0, 0.0));
            planet.name = "Planet".to_string();
            let id = planet.id;
            let sector = universe.sectors.add(RIGHT_SECTOR).with_owner(player);
            sector.with_celestial(planet);
            let colony = universe.stations.add(right(200.0, 0.0), "Colony", player);
            colony.with_colony(id);
            universe
                .gate_pairs
                .add(left(300.0, 0.0), right(-300.0, 0.0));
            universe.ships.add(
                FIGHTER_SHIP_CONFIG_ID,
                left(150.0, 0.0),
                0.0,
                "Our Fighter",
                ShipBehaviorSaveData::HoldPosition,
                player,
            );
        },
    );
    let names = ["Our Fighter", "Their Ship", "Colony"];
    let [us, them, colony] = names.map(|x| find_by_name(&mut app, x));
    let faction_id = get::<Owner>(&app, them).faction_id;
    let mut colony = app.world_mut().entity_mut(colony);
    colony.insert(Owner { faction_id });
    select(&mut app, "Our Fighter");
    open_menu(&mut app, Some("Planet"));
    let peaceful = ["Move There", "Dock"];
    assert_eq!(peaceful[..], visible_entries(&app, "Planet"));

    let factions = [us, them].map(|x| get::<Owner>(&app, x).faction_id);
    let mut wars = app.world_mut().resource_mut::<Wars>();
    wars.start(factions[0], factions[1]);
    open_menu(&mut app, Some("Planet"));
    let entries = ["Move There", "Bombard Planet", "Dock"];
    assert_eq!(entries[..], visible_entries(&app, "Planet"));
}

#[test]
fn only_ships_that_are_able_to_do_something_are_told_to_do_it() {
    let mut app = create_universe();
    for ship in EVERYONE {
        select(&mut app, ship);
    }
    let asteroid = single::<Asteroid>(&mut app);
    let asteroid = get::<Asteroid>(&app, asteroid).id();
    let gas_giant = single::<GasGiant>(&mut app);
    let gas_giant = get::<Celestial>(&app, gas_giant).id;
    let construction_site = single::<ConstructionSite>(&mut app);
    let construction_site = get::<ConstructionSite>(&app, construction_site).id;
    let their_ship = id_of(&mut app, "Their Ship");
    let station = find_by_name(&mut app, "Our Station");
    let station = get::<Station>(&app, station).id;

    for (target, order, ships, task) in [
        (
            None,
            "Move There",
            EVERYONE.as_slice(),
            RequestedTask::MoveToPosition {
                position: left(10.0, 20.0),
            },
        ),
        (
            Some(ASTEROID),
            "Move There",
            &EVERYONE,
            RequestedTask::MoveToEntity {
                target: asteroid.into(),
            },
        ),
        (
            Some(ASTEROID),
            "Mine Asteroid (1 of 4 ships)",
            &["Our Miner"],
            RequestedTask::MineAsteroid { target: asteroid },
        ),
        (
            Some(GAS_GIANT),
            "Harvest Hydrogen (1 of 4 ships)",
            &["Our Harvester"],
            RequestedTask::HarvestGas {
                target: gas_giant,
                gas: HYDROGEN,
            },
        ),
        (
            Some(GATE),
            "Travel to [1,0]",
            &EVERYONE,
            RequestedTask::MoveToSector {
                sector: RIGHT_SECTOR,
            },
        ),
        (
            Some("Their Ship"),
            "Follow Target",
            &EVERYONE,
            RequestedTask::Follow { target: their_ship },
        ),
        (
            Some("Our Station"),
            "Dock",
            &EVERYONE,
            RequestedTask::DockAtEntity {
                target: station.into(),
            },
        ),
        (
            Some("Our Station"),
            "Construct (1 of 4 ships)",
            &["Our Builder"],
            RequestedTask::Construct {
                target: construction_site,
            },
        ),
    ] {
        open_menu(&mut app, target);
        click(&mut app, order);
        assert!(!is_open(&app));

        let commands = take_commands(&mut app);
        let [
            PlayerCommand::GiveTask {
                ships: actual_ships,
                task: actual_task,
                insertion_mode: TaskInsertionMode::Append,
            },
        ] = commands.as_slice()
        else {
            panic!("Unexpected commands: {commands:?}");
        };
        assert_eq!(&task, actual_task);
        let expected_ships: HashSet<_> = ships.iter().map(|x| id_of(&mut app, x)).collect();
        assert_eq!(expected_ships, actual_ships.iter().copied().collect());
    }
}

#[rstest]
#[case::station(Some("Our Station"), &["Supplier", "Seller", "Station Trader"], "Station Trader")]
#[case::generator(None, &["Supplier"], "Supplier")]
fn all_selected_ships_can_be_assigned_to_a_building(
    #[case] station: Option<&str>,
    #[case] jobs: &[&str],
    #[case] picked: &str,
) {
    let mut app = create_universe();
    let ships = ["Our Ship", "Our Miner"];
    for ship in ships {
        select(&mut app, ship);
    }
    let target = match station {
        Some(name) => find_by_name(&mut app, name),
        None => generator_of(&app, RIGHT_SECTOR),
    };
    let assignment = match station {
        Some(_) => TradeAssignment::StationTrader {
            station: get::<Station>(&app, target).id,
            at_any_price: true,
        },
        None => TradeAssignment::Supplier {
            building: SuppliedBuilding::Generator(RIGHT_SECTOR),
            at_any_price: true,
        },
    };
    set_paused(&mut app, true);
    open_menu_with(&mut app, None, |x| x.target = Some(target));
    click(&mut app, "Assign Ships");
    assert_eq!(jobs, visible_entries(&app, "⏵"));
    click(&mut app, picked);
    assert!(!is_open(&app));

    let commands = take_commands(&mut app);
    assert_eq!(ships.len(), commands.len());
    for ship in ships {
        let expected = PlayerCommand::ChangeRole {
            ship: id_of(&mut app, ship),
            role: ShipRole::AssignedTrade(assignment),
            cancel_tasks: false,
        };
        assert!(commands.contains(&expected), "{commands:?}");
    }

    // It looks as if that has already happened
    let miner = find_by_name(&mut app, "Our Miner");
    deselect(&mut app, miner);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, picked));
}

/// There's one in the left sector, which is ours, and the right one is dormant.
#[rstest]
#[case::ours(
    LEFT_SECTOR,
    "Supply Generator",
    "No energy cells, or no space for them"
)]
#[case::dormant(
    RIGHT_SECTOR,
    "Claim Sector",
    "Ships need to have energy cells on board"
)]
fn energy_cells_can_be_delivered_to_generators(
    #[case] sector: Hex,
    #[case] name: &str,
    #[case] hint: &str,
) {
    let mut app = create_universe();
    for ship in ["Our Ship", "Our Miner"] {
        let ship = select(&mut app, ship);
        give(&mut app, ship, IRON, 1);
    }
    let generator = generator_of(&app, sector);
    set_storage_space(&mut app, generator, ENERGY_CELLS, 100);
    let open = |app: &mut App| open_menu_with(app, None, |x| x.target = Some(generator));
    open(&mut app);
    let expected = ["Move There", name, "⏵", "Assign Ships", "⏵"];
    assert_eq!(expected, *visible_entries(&app, GENERATOR));
    click(&mut app, name);
    assert_eq!([hint], *visible_entries(&app, "⏵"));

    let ship = find_by_name(&mut app, "Our Ship");
    give(&mut app, ship, ENERGY_CELLS, 5);
    run_ticks(&mut app, 5);
    click(&mut app, &format!("{name} (1 of 2 ships)"));
    let expected = ["Energy Cells", "5", "1 of 2 ships", "Unload"];
    assert_eq!(expected, *visible_entries(&app, "On Board"));
    click(&mut app, "Unload");
    let target = PersistentEntityId::Generator(sector);
    let data = ExchangeWareData::Sell(ENERGY_CELLS, 5);
    let expected = exchange(&mut app, "Our Ship", data, target);
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn nobody_supplies_the_generator_of_someone_else() {
    let mut app = create_universe();
    let ship = select(&mut app, "Our Ship");
    give(&mut app, ship, ENERGY_CELLS, 5);
    let generator = generator_of(&app, LEFT_SECTOR);
    let station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, station).faction_id;
    app.world_mut()
        .entity_mut(generator)
        .insert(Owner { faction_id });
    open_menu_with(&mut app, None, |x| x.target = Some(generator));
    assert_eq!(["Move There"], *visible_entries(&app, GENERATOR));
}

#[test]
fn goods_can_be_delivered_to_closed_gates() {
    const DELIVER: &str = "Deliver Goods";
    let mut app = create_universe();
    let ships = ["Our Ship", "Our Miner"].map(|x| select(&mut app, x));
    let gate = find_by_name(&mut app, CLOSED_GATE);
    give(&mut app, ships[0], SILICA, 5);

    // Nobody gets to the other side
    open_menu(&mut app, Some(CLOSED_GATE));
    let expected = ["Move There", DELIVER, "⏵"];
    assert_eq!(expected, *visible_entries(&app, CLOSED_GATE));
    click(&mut app, DELIVER);
    let expected = ["Nothing on board that's still needed"];
    assert_eq!(expected, *visible_entries(&app, "⏵"));

    give(&mut app, ships[0], IRON, 5);
    run_ticks(&mut app, 5);
    click(&mut app, &format!("{DELIVER} (1 of 2 ships)"));
    let expected = ["Iron Ore", "5", "1 of 2 ships", "Unload"];
    assert_eq!(expected, *visible_entries(&app, "On Board"));
    click(&mut app, "Unload");
    let target = PersistentEntityId::Gate(get::<Gate>(&app, gate).id());
    let data = ExchangeWareData::Sell(IRON, 5);
    let expected = exchange(&mut app, "Our Ship", data, target);
    assert_eq!(vec![expected], take_commands(&mut app));

    // It's up to whoever owns the sector
    let their_station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, their_station).faction_id;
    let sector = find_sector(&mut app, LEFT_SECTOR);
    app.world_mut()
        .entity_mut(sector)
        .insert(Owner { faction_id });
    open_menu(&mut app, Some(CLOSED_GATE));
    assert_eq!(["Move There"], *visible_entries(&app, CLOSED_GATE));
}

fn generator_of(app: &App, sector: Hex) -> Entity {
    let generators = app.world().resource::<GeneratorIdMap>();
    (*generators.get_entity(&sector).unwrap()).into()
}

/// Two of our ships are selected. Both of them have enough space for ten pieces of iron.
fn create_universe_with_iron(stored_in_station: u32) -> App {
    let mut app = create_universe();
    let station = find_by_name(&mut app, "Our Station");
    give(&mut app, station, IRON, stored_in_station);
    for name in ["Our Ship", "Our Miner"] {
        let ship = select(&mut app, name);
        set_storage_space(&mut app, ship, IRON, 10);
    }
    app
}

fn open_exchange_menu(app: &mut App) {
    open_menu(app, Some("Our Station"));
    click(app, "Exchange Goods");
}

fn exchange(
    app: &mut App,
    ship: &str,
    data: ExchangeWareData,
    target: PersistentEntityId,
) -> PlayerCommand {
    PlayerCommand::GiveTask {
        ships: vec![id_of(app, ship)],
        task: RequestedTask::ExchangeWares { target, data },
        insertion_mode: TaskInsertionMode::Append,
    }
}

/// Grabs the handle that's next to the number, and drags it to another position.
fn drag_slider(app: &mut App, amount: egui::Rect, to: egui::Pos2) {
    let handle = amount.center() - egui::vec2(40.0, 0.0);
    move_mouse(app, handle);
    press_mouse_button(app, handle, true);
    move_mouse(app, to);
    press_mouse_button(app, to, false);
    run_ticks(app, 5);
}

fn station_id(app: &mut App) -> PersistentEntityId {
    let station = find_by_name(app, "Our Station");
    get::<Station>(app, station).id.into()
}

#[test]
fn ships_load_as_much_as_possible_by_default() {
    let mut app = create_universe_with_iron(15);
    open_exchange_menu(&mut app);
    let expected = ["Iron Ore", "15", "2 of 2 ships", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));

    // There's more than what fits into both of them
    let station = find_by_name(&mut app, "Our Station");
    give(&mut app, station, IRON, 100);
    run_ticks(&mut app, 5);
    let expected = ["Iron Ore", "20", "2 of 2 ships", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));

    click(&mut app, "Load");
    assert!(!is_open(&app));
    let target = station_id(&mut app);
    let expected = ["Our Ship", "Our Miner"]
        .map(|x| exchange(&mut app, x, ExchangeWareData::Buy(IRON, 10), target.clone()));
    assert_eq!(expected.to_vec(), take_commands(&mut app));
}

#[test]
fn goods_can_be_unloaded_in_two_places() {
    let mut app = create_universe_with_iron(0);
    let ship = find_by_name(&mut app, "Our Miner");
    give(&mut app, ship, IRON, 5);
    give(&mut app, ship, SILICA, 1);
    open_menu(&mut app, Some("Our Station"));
    click(&mut app, "Exchange Goods (1 of 2 ships)");
    let expected = [
        ["Iron Ore", "5", "1 of 2 ships", "Unload"].as_slice(),
        &["Silica", "1", "1 of 2 ships", "Unload"],
        &["Needed for Construction"],
        &["Iron Ore", "5", "1 of 2 ships", "Unload"],
    ];
    assert_eq!(expected.concat(), visible_entries(&app, "On Board"));

    let buttons: Vec<_> = find_all(&app, "Unload");
    let construction_site = single::<ConstructionSite>(&mut app);
    let construction_site = get::<ConstructionSite>(&app, construction_site).id.into();
    let station = station_id(&mut app);
    for (index, item, amount, target) in [
        (0, IRON, 5, station.clone()),
        (1, SILICA, 1, station),
        (2, IRON, 5, construction_site),
    ] {
        open_menu(&mut app, Some("Our Station"));
        click(&mut app, "Exchange Goods (1 of 2 ships)");
        click_at(&mut app, buttons[index].center());
        let data = ExchangeWareData::Sell(item, amount);
        let expected = vec![exchange(&mut app, "Our Miner", data, target)];
        assert_eq!(expected, take_commands(&mut app));
    }

    // Changing one of them doesn't have an effect on the other one
    open_menu(&mut app, Some("Our Station"));
    click(&mut app, "Exchange Goods (1 of 2 ships)");
    let amount = find_all(&app, "5")[0];
    let left_end = amount.center() - egui::vec2(500.0, 0.0);
    drag_slider(&mut app, amount, left_end);
    let entries = visible_entries(&app, "On Board");
    assert_eq!(["Iron Ore", "1"], entries[..2]);
    assert_eq!(["Iron Ore", "5", "1 of 2 ships", "Unload"], entries[9..]);
}

#[test]
fn the_amount_can_be_changed() {
    let mut app = create_universe_with_iron(15);
    open_exchange_menu(&mut app);
    // All the way to the left, which means that the mouse ends up on top of another entry
    let amount = find_text(&app, "15");
    let other_entry = find_text(&app, "Dock").center();
    drag_slider(&mut app, amount, other_entry);
    let expected = ["Iron Ore", "1", "1 of 2 ships", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));

    // As usual, the submenu is gone as soon as the mouse comes back and points at something else
    move_mouse(&mut app, amount.center());
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "In Storage"));
    move_mouse(&mut app, other_entry);
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, "In Storage"));
    assert!(is_open(&app));

    // The amount doesn't change anymore, not even if there's more
    let station = find_by_name(&mut app, "Our Station");
    give(&mut app, station, IRON, 100);
    click(&mut app, "Exchange Goods");
    assert_eq!(expected, *visible_entries(&app, "In Storage"));

    click(&mut app, "Load");
    let target = station_id(&mut app);
    let expected = exchange(&mut app, "Our Ship", ExchangeWareData::Buy(IRON, 1), target);
    assert_eq!(vec![expected], take_commands(&mut app));

    // The next menu starts at the maximum again
    open_exchange_menu(&mut app);
    let expected = ["Iron Ore", "20", "2 of 2 ships", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));
}

#[test]
fn the_amount_is_lower_as_long_as_there_is_not_enough_space() {
    let mut app = create_universe_with_iron(100);
    open_exchange_menu(&mut app);
    let amount = find_text(&app, "20");
    let handle = amount.center() - egui::vec2(40.0, 0.0);
    drag_slider(&mut app, amount, handle - egui::vec2(20.0, 0.0));
    let amount = visible_entries(&app, "In Storage")[1].to_string();
    assert!((11..20).contains(&amount.parse().unwrap()), "{amount}");

    let ship = find_by_name(&mut app, "Our Miner");
    deselect(&mut app, ship);
    let expected = ["Iron Ore", "10", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));
    select(&mut app, "Our Miner");
    let expected = ["Iron Ore", &amount, "2 of 2 ships", "Load"];
    assert_eq!(expected, *visible_entries(&app, "In Storage"));
}

#[test]
fn sometimes_there_is_nothing_to_exchange() {
    let mut app = create_universe_with_iron(0);
    open_exchange_menu(&mut app);
    assert!(is_visible(&app, "Nothing to load or unload"));
}

#[test]
fn urgent_orders_are_done_first() {
    let mut app = create_universe();
    let ship = select(&mut app, "Our Ship");
    open_menu(&mut app, None);
    // The ship doesn't have anything else to do
    assert!(!is_visible(&app, "Ctrl"));

    let sector = find_sector(&mut app, LEFT_SECTOR);
    enqueue(&mut app, ship, [move_to(sector, Vec2::ZERO).into()]);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "Hold Ctrl to do this first"));
    change_key(
        &mut app,
        KeyCode::ControlLeft,
        Key::Control,
        ButtonState::Pressed,
    );
    assert!(!is_visible(&app, "Hold Ctrl to do this first"));
    assert!(is_visible(&app, "This will be done first"));

    click(&mut app, "Move There");
    let expected = PlayerCommand::GiveTask {
        ships: vec![id_of(&mut app, "Our Ship")],
        task: RequestedTask::MoveToPosition {
            position: left(10.0, 20.0),
        },
        insertion_mode: TaskInsertionMode::Prepend,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn waypoints_can_be_removed() {
    let mut app = create_universe();
    select(&mut app, "Our Miner");
    let ship = select(&mut app, "Our Ship");
    let sector = find_sector(&mut app, LEFT_SECTOR);
    // The ship is going to come back to the first one
    let positions = [Vec2::ZERO, Vec2::X, Vec2::ZERO];
    enqueue(&mut app, ship, positions.map(|x| move_to(sector, x).into()));
    app.update();
    let waypoints = [0, 2].map(|index| Waypoint {
        ship: get::<Ship>(&app, ship).id(),
        task: task_id(&app, ship, index).unwrap(),
    });
    open_menu_with(&mut app, None, |x| {
        // They might be right next to the border of their sector
        x.position = None;
        x.waypoints.extend(waypoints);
    });
    let expected = [
        "Remove Waypoint (1 of 2 ships)",
        "Hold Ctrl to do this first",
    ];
    assert_eq!(expected, *visible_entries(&app, "Waypoint"));

    click(&mut app, expected[0]);
    let commands = take_commands(&mut app);
    let [PlayerCommand::RemoveWaypoints { waypoints: removed }] = commands.as_slice() else {
        panic!("Unexpected commands: {commands:?}");
    };
    let removed: HashSet<_> = removed.iter().copied().collect();
    assert_eq!(HashSet::from_iter(waypoints), removed);
    assert!(!is_open(&app));
}

#[test]
fn the_menu_is_never_empty() {
    let mut app = create_universe();
    select(&mut app, "Our Miner");
    open_menu_with(&mut app, None, |x| {
        x.position = Some(LocalHexPosition::new(ISOLATED_SECTOR, Vec2::ZERO));
    });
    let expected = ["There's no way to get there"];
    assert_eq!(expected, *visible_entries(&app, "Sector [0,5]"));
}

#[rstest]
#[case::escape(|x: &mut App| press_key(x, KeyCode::Escape, Key::Escape))]
#[case::click_on_a_window(|x: &mut App| click(x, "Stats"))]
fn the_menu_can_be_closed(#[case] close: fn(&mut App)) {
    let mut app = create_universe_with_iron(10);
    let ship = find_by_name(&mut app, "Our Miner");
    deselect(&mut app, ship);
    for has_submenu in [false, true] {
        open_menu(&mut app, Some("Our Station"));
        if has_submenu {
            click(&mut app, "Exchange Goods");
            // It might be a bit hard to hit the slider
            click(&mut app, "In Storage");
        }
        assert!(is_open(&app));
        close(&mut app);
        assert!(!is_open(&app));
        assert!(!is_visible(&app, "Move There"));
        assert!(!is_visible(&app, "Continue (Esc)"));
    }
    assert!(take_commands(&mut app).is_empty());
}

fn create_universe_with_crate() -> App {
    create_app_with(
        |_| {},
        |universe, _| universe.add_cargo_crate(left(50.0, 0.0), vec![(IRON, 5)]),
    )
}

#[test]
fn crates_can_be_emptied_and_filled() {
    let mut app = create_universe_with_crate();
    let ship = select(&mut app, "Our Ship");
    give(&mut app, ship, SILICA, 2);
    let cargo_crate = single::<CargoCrate>(&mut app);
    let cargo_crate = PersistentEntityId::from(get::<CargoCrate>(&app, cargo_crate).id());

    for (button, data) in [
        ("Load", ExchangeWareData::Buy(IRON, 5)),
        ("Unload", ExchangeWareData::Sell(SILICA, 2)),
    ] {
        open_menu(&mut app, Some("Cargo Crate"));
        click(&mut app, "Exchange Goods");
        let expected = ["Iron Ore", "5", "Load", "On Board", "Silica", "2", "Unload"];
        assert_eq!(expected, *visible_entries(&app, "Inside the Crate"));
        // One of these is a part of the other one
        let position = find_all(&app, button)[0];
        click_at(&mut app, position.center());
        let expected = exchange(&mut app, "Our Ship", data, cargo_crate.clone());
        assert_eq!(vec![expected], take_commands(&mut app));
    }
}

#[test]
fn goods_can_be_transferred_between_our_ships() {
    let mut app = create_universe();
    let other_ship = find_by_name(&mut app, "Our Miner");
    give(&mut app, other_ship, IRON, 3);
    select(&mut app, "Our Ship");

    open_menu(&mut app, Some("Our Miner"));
    click(&mut app, "Exchange Goods");
    let expected = ["Iron Ore", "3", "Load"];
    assert_eq!(expected, *visible_entries(&app, "On the Other Ship"));
    click(&mut app, "Load");
    let target = id_of(&mut app, "Our Miner").into();
    let expected = exchange(&mut app, "Our Ship", ExchangeWareData::Buy(IRON, 3), target);
    assert_eq!(vec![expected], take_commands(&mut app));

    // There's nobody else who could exchange anything
    let ship = find_by_name(&mut app, "Our Ship");
    deselect(&mut app, ship);
    select(&mut app, "Our Miner");
    open_menu(&mut app, Some("Our Miner"));
    assert!(!is_visible(&app, "Exchange Goods"));
}

#[test]
fn a_single_ship_hauls_a_wreck() {
    let mut app = create_app_with(
        |station| {
            station.with_recycling(1, RECYCLING_MODULE_T1_ID);
        },
        |universe, player| {
            let config = MOCK_MINING_SHIP_CONFIG_ID;
            universe.add_wreck(config, left(50.0, 0.0), vec![(IRON, 5)]);
            for i in 0..2 {
                universe.ships.add(
                    TUG_SHIP_CONFIG_ID,
                    left(50.0, 50.0 + 50.0 * i as f32),
                    0.0,
                    format!("Tug {i}"),
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    );
    const HAUL: &str = "Haul to Recycling Station";
    let wreck = single::<Wreck>(&mut app);
    let name = app.world().get::<Name>(wreck).unwrap().to_string();

    // Everyone is able to take the cargo
    let ship = select(&mut app, "Our Ship");
    open_menu(&mut app, Some(&name));
    assert!(is_visible(&app, "Take Cargo"));
    assert!(!is_visible(&app, HAUL));
    deselect(&mut app, ship);

    select(&mut app, "Tug 0");
    select(&mut app, "Tug 1");
    open_menu(&mut app, Some(&name));
    click(&mut app, HAUL);
    let station = find_by_name(&mut app, "Our Station");
    let expected = PlayerCommand::GiveTask {
        ships: vec![id_of(&mut app, "Tug 0")],
        task: RequestedTask::RecycleWreck {
            target: get::<Wreck>(&app, wreck).id(),
            station: get::<Station>(&app, station).id,
        },
        insertion_mode: TaskInsertionMode::Append,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn cargo_can_be_dropped_into_space() {
    let mut app = create_universe();
    let ship = select(&mut app, "Our Ship");
    open_menu(&mut app, None);
    assert!(!is_visible(&app, "Drop Cargo"));

    give(&mut app, ship, IRON, 3);
    open_menu(&mut app, None);
    click(&mut app, "Drop Cargo");
    let expected = ["Iron Ore", "3", "Drop"];
    assert_eq!(expected, *visible_entries(&app, "On Board"));
    let button = find_all(&app, "Drop")[0];
    click_at(&mut app, button.center());
    let expected = PlayerCommand::GiveTask {
        ships: vec![id_of(&mut app, "Our Ship")],
        task: RequestedTask::DropCargo {
            position: left(10.0, 20.0),
            item: IRON,
            amount: 3,
        },
        insertion_mode: TaskInsertionMode::Append,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}
