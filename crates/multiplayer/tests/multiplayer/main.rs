//! What it's like to play with others. All of them are part of the same process, and so is the network in between.

mod connection;
mod network;

use crate::network::{
    MILLISECONDS_PER_FRAME, Network, Player, Quality, TICK, TestDirectory, create_test_app,
    set_name,
};
use bevy::prelude::{App, Entity, Vec2, With};
use bevy_renet::renet::DefaultChannel;
use bevy_renet::{RenetClient, RenetServer};
use common::commands::TaskInsertionMode;
use common::components::production_facility::ProductionFacility;
use common::components::task_queue::TaskQueue;
use common::components::{
    CargoCrate, ClosedGate, Gate, InSector, LocalPlayerFaction, Ship, Station, UnexploredGate,
};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::simulation_time::SimulationTimestamp;
use common::types::entity_id_map::{GateIdMap, SectorIdMap};
use common::types::map_settings::MapSettings;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentAsteroidId, PersistentFactionId, PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_role::ShipRole;
use common::types::universe_seed::UniverseSeed;
use economy::{ExchangeWareData, Inventory};
use game_data::{
    ConstructableModuleId, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemId, REFINED_METALS_ITEM_ID,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID,
};
use multiplayer::{Host, JoinedPlayer, PlayerState};
use persistence::data::{
    AsteroidSaveData, AutoMineStateSaveData, ShipBehaviorSaveData, UniverseSaveData,
};
use persistence::save_file;
use player_commands::{PlayerCommand, RequestedTask, SentCommand};
use rstest::rstest;
use save_games::{create_snapshot, load_universe};
use test_utils::helpers::*;
use universe_builder::sector_builder::SectorAsteroidBuilder;

const FIRST: u64 = 1;
const SECOND: u64 = 2;

fn asteroids() -> SectorAsteroidBuilder {
    let mut asteroids = SectorAsteroidBuilder::new().with_average_velocity(Vec2::X);
    asteroids.asteroid_materials.push(IRON_ORE_ITEM_ID);
    for i in 0..10 {
        asteroids.live_asteroids.push(AsteroidSaveData {
            id: PersistentAsteroidId::next(),
            manifest_id: IRON_ASTEROID_ID,
            ore_item_id: IRON_ORE_ITEM_ID,
            ore_current: 60,
            ore_max: 60,
            position: Vec2::new(-100.0 + i as f32 * 20.0, -50.0),
            rotation: 0.0,
            velocity: Vec2::new(0.5, 0.1),
            angular_velocity: 0.0001,
            lifetime: SimulationTimestamp::from(i as u64 * 10_000),
            origin: None,
        });
    }
    asteroids
}

/// Miners deliver ore to a forge in the other sector, and some ships are waiting for orders.
fn create_universe() -> App {
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_asteroids(asteroids())
        .with_owner(faction);
    universe.sectors.add(RIGHT_SECTOR).with_owner(faction);
    universe
        .gate_pairs
        .add(left(250.0, 0.0), right(-250.0, 0.0));
    universe.gate_pairs.add_closed(
        left(0.0, 250.0),
        right(0.0, 250.0),
        [(REFINED_METALS_ITEM_ID, 20)],
    );
    universe
        .stations
        .add(right(0.0, 150.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            5,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        );

    let miner = ShipBehaviorSaveData::AutoMine {
        mined_ore: IRON_ORE_ITEM_ID,
        state: AutoMineStateSaveData::Mining,
    };
    let idle = ShipBehaviorSaveData::HoldPosition;
    for i in 0..10 {
        for (config, y, name, behavior) in [
            (MOCK_MINING_SHIP_CONFIG_ID, 0.0, "Miner", miner),
            (MOCK_TRANSPORT_SHIP_CONFIG_ID, 50.0, "Trader", idle),
            (
                MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
                100.0,
                "Builder",
                ShipBehaviorSaveData::AutoConstruct,
            ),
        ] {
            universe.ships.add(
                config,
                left(i as f32 * 10.0, y),
                0.0,
                format!("{name} {i}"),
                behavior,
                faction,
            );
        }
    }

    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    app
}

/// Whatever somebody has been doing before they join.
fn create_other_universe() -> App {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    let behavior = ShipBehaviorSaveData::HoldPosition;
    universe.add_ship(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        left(0.0, 0.0),
        "Lonely",
        behavior,
    );
    let mut app = universe.build();
    app.insert_resource(LocalPlayerFaction {
        faction_id: PersistentFactionId::next(),
    });
    app
}

/// Somebody who has just started the game.
fn create_main_menu() -> App {
    let mut app = create_other_universe();
    leave_universe(&mut app);
    assert_eq!(0, count::<With<Ship>>(&mut app));
    // These only exist once there has been a universe
    let world = app.world_mut();
    world.remove_resource::<LocalPlayerFaction>();
    world.remove_resource::<UniverseSeed>();
    world.remove_resource::<MapSettings>();
    app
}

/// Everyone is already playing.
fn create_network(quality: Quality, clients: &[u64]) -> Network {
    let mut network = Network::new(create_universe(), quality);
    for id in clients {
        network.join(*id, create_other_universe());
    }
    network.wait_for_clients();
    network
}

fn ship(app: &mut App, name: &str) -> PersistentShipId {
    let entity = find_by_name(app, name);
    get::<common::components::Ship>(app, entity).id()
}

fn move_to_position(player: &mut Player, name: &str, position: Vec2) -> SentCommand {
    let ship = ship(&mut player.app, name);
    player.send(PlayerCommand::GiveTask {
        ships: vec![ship],
        task: RequestedTask::MoveToPosition {
            position: left(position.x, position.y),
        },
        insertion_mode: TaskInsertionMode::Prepend,
    })
}

fn assert_has_moved_to(player: &mut Player, name: &str, position: Vec2) {
    let entity = find_by_name(&mut player.app, name);
    let distance = get::<SectorPosition>(&player.app, entity)
        .local_position
        .distance(position);
    assert!(distance < 20.0, "{name} is still {distance} away");
}

/// Compares all ticks that have been simulated by both of them since then.
///
/// # Returns
/// How many ticks that were.
fn assert_same_universe(host: &Player, client: &Player, since: u32) -> usize {
    let mut result = 0;
    for (tick, actual) in client.snapshots().range(since..) {
        if let Some(expected) = host.snapshots().get(tick) {
            assert!(expected == actual, "Difference in tick {tick}!");
            result += 1;
        }
    }
    result
}

#[rstest]
#[case::perfect(Quality::PERFECT)]
#[case::same_country(Quality { latency: 15, jitter: 5, lost_packets: 0 })]
#[case::other_side_of_the_world(Quality { latency: 150, jitter: 20, lost_packets: 1 })]
#[case::terrible(Quality { latency: 50, jitter: 100, lost_packets: 20 })]
fn everyone_ends_up_with_the_same_universe(#[case] quality: Quality) {
    let mut network = create_network(quality, &[FIRST]);
    let start = network.host.tick();

    let host_target = Vec2::new(0.0, 250.0);
    let client_target = Vec2::new(0.0, -250.0);
    move_to_position(&mut network.host, "Trader 0", host_target);
    move_to_position(network.client(FIRST), "Trader 1", client_target);
    network.run(5 * TICK);

    // The ones who arrive later get everything that has already happened
    network.join(SECOND, create_other_universe());
    network.wait_for_clients();
    let second_start = network.client(SECOND).tick();

    network.client(FIRST).send(PlayerCommand::PlaceStation {
        position: right(-100.0, -200.0),
        name: "Second Forge".into(),
    });
    let trader = ship(&mut network.client(SECOND).app, "Trader 2");
    network.client(SECOND).send(PlayerCommand::ChangeRole {
        ship: trader,
        role: ShipRole::Trade,
        cancel_tasks: false,
    });
    let forge = find_by_name(&mut network.client(SECOND).app, "Forge");
    let forge = get::<Station>(&network.client(SECOND).app, forge).id;
    network.client(SECOND).send(PlayerCommand::ChangeModules {
        station: forge,
        changes: ModuleChanges {
            amounts: [(
                ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
                4,
            )]
            .into(),
            build_order: Vec::new(),
            cancelled: Default::default(),
        },
    });
    network.run(400 * TICK);

    let ids: Vec<_> = network.clients.keys().copied().collect();
    for id in ids {
        let client = network.client(id);
        find_by_name(&mut client.app, "Second Forge");
        assert_has_moved_to(client, "Trader 0", host_target);
        assert_has_moved_to(client, "Trader 1", client_target);
        assert_eq!(ShipRole::Trade, {
            let trader = find_by_name(&mut client.app, "Trader 2");
            role_of(&client.app, trader)
        });
        let forge = find_by_name(&mut client.app, "Forge");
        let production = get::<ProductionFacility>(&client.app, forge);
        let modules = &production.modules[&REFINED_METALS_PRODUCTION_MODULE_T0_ID.into()];
        assert_eq!(4, modules.amount);
    }

    let [first, second] = [&network.clients[&FIRST], &network.clients[&SECOND]];
    assert!(assert_same_universe(&network.host, first, start) > 30);
    assert!(assert_same_universe(&network.host, second, second_start) > 30);

    // Their own one and that of the host. If we had to repair anything, there would be more.
    assert_eq!([2, 2], [first, second].map(Player::loaded_universes));

    // Nobody may be further behind than necessary. A lost packet has to be sent again, which takes a while.
    for client in [first, second] {
        let delay = network.host.tick() - client.tick();
        let reserve = if quality.lost_packets > 0 { 10 } else { 4 };
        let expected = ((quality.latency + quality.jitter) / TICK) as u32 + reserve;
        assert!(delay <= expected, "{delay} instead of {expected}");
    }
}

/// Each of them delivers a part of the goods, and both of them want to be the one who opens it.
#[test]
fn gates_are_opened_together() {
    const METALS: ItemId = REFINED_METALS_ITEM_ID;
    let quality = Quality {
        latency: 50,
        jitter: 20,
        lost_packets: 1,
    };
    let mut host = create_universe();
    for i in 0..2 {
        let trader = find_by_name(&mut host, &format!("Trader {i}"));
        give(&mut host, trader, METALS, 10);
    }
    let mut network = Network::new(host, quality);
    network.join(FIRST, create_other_universe());
    network.wait_for_clients();
    let start = network.host.tick();

    let gate = |player: &mut Player| {
        let world = player.app.world_mut();
        let mut gates = world.query_filtered::<(&Gate, &InSector<Gate>), With<ClosedGate>>();
        let sector = world.resource::<SectorIdMap>().get_entity(&LEFT_SECTOR);
        let sector = *sector.unwrap();
        let mut gates = gates.iter(world);
        gates.find(|x| x.1.sector() == sector).unwrap().0.id()
    };
    let gate = gate(&mut network.host);
    let gate_entity = |player: &Player| {
        let gates = player.app.world().resource::<GateIdMap>();
        Entity::from(*gates.get_entity(&gate).unwrap())
    };
    let deliver = |player: &mut Player, trader: &str| {
        let ship = ship(&mut player.app, trader);
        player.send(PlayerCommand::GiveTask {
            ships: vec![ship],
            task: RequestedTask::ExchangeWares {
                target: gate.into(),
                data: ExchangeWareData::Sell(METALS, 10),
            },
            insertion_mode: TaskInsertionMode::Append,
        });
    };
    let supply = PlayerCommand::SupplyGate {
        gate,
        is_enabled: true,
    };
    network.client(FIRST).send(supply);
    deliver(&mut network.host, "Trader 0");
    deliver(network.client(FIRST), "Trader 1");
    network.run(250 * TICK);

    for player in [&network.host, &network.clients[&FIRST]] {
        let entity = gate_entity(player);
        assert_eq!(1, get::<ClosedGate>(&player.app, entity).suppliers.len());
        assert_eq!(20, stored(&player.app, entity, METALS));
    }

    network.host.send(PlayerCommand::OpenGate { gate });
    let open = PlayerCommand::OpenGate { gate };
    network.client(FIRST).send(open);
    network.run(50 * TICK);
    for player in [&network.host, &network.clients[&FIRST]] {
        let entity = gate_entity(player);
        assert!(player.app.world().get::<ClosedGate>(entity).is_none());
    }
    let client = &network.clients[&FIRST];
    assert!(assert_same_universe(&network.host, client, start) > 20);
    assert_eq!(2, client.loaded_universes());
}

/// The host doesn't tell anyone what's in there, all of them already know.
#[test]
fn new_sectors_are_the_same_for_everyone() {
    let quality = Quality {
        latency: 50,
        jitter: 20,
        lost_packets: 1,
    };
    let faction = PersistentFactionId::next();
    let mut host = create_test_app().with_random_map(42, faction).build();
    host.insert_resource(LocalPlayerFaction {
        faction_id: faction,
    });
    let mut gates = host.world_mut().query::<(&Gate, Entity, &UnexploredGate)>();
    let gates = gates.iter(host.world());
    let gates: Vec<_> = gates.map(|(gate, entity, _)| (gate.id(), entity)).collect();
    for (_, entity) in &gates {
        let goods = get::<ClosedGate>(&host, *entity).required_goods.clone();
        for (item, amount) in goods {
            give(&mut host, *entity, item, amount);
        }
    }

    let mut network = Network::new(host, quality);
    network.join(FIRST, create_other_universe());
    network.wait_for_clients();
    let start = network.host.tick();
    // The second one joins as soon as there's already something new
    for (i, (gate, _)) in gates.iter().enumerate() {
        let gate = PlayerCommand::OpenGate { gate: *gate };
        match i % 2 {
            0 => network.host.send(gate),
            _ => network.client(FIRST).send(gate),
        };
        network.run(10 * TICK);
    }
    network.join(SECOND, create_other_universe());
    network.wait_for_clients();
    network.run(50 * TICK);

    let sectors = |player: &Player| {
        player
            .app
            .world()
            .resource::<SectorIdMap>()
            .id_to_entity()
            .len()
    };
    for client in network.clients.values() {
        assert!(sectors(client) > 1 + gates.len());
        assert_eq!(sectors(&network.host), sectors(client));
        assert!(assert_same_universe(&network.host, client, start) > 3);
    }
}

/// They have to get to the host and back first, but it shouldn't take any longer than that.
#[rstest]
#[case::perfect(0, 250)]
#[case::same_continent(25, 300)]
#[case::other_side_of_the_world(150, 550)]
fn players_do_not_wait_too_long_for_their_commands(#[case] latency: u64, #[case] max_delay: u64) {
    let quality = Quality {
        latency,
        jitter: 5,
        lost_packets: 0,
    };
    let mut network = create_network(quality, &[FIRST]);
    // Every one of them is sent at another point in between two ticks
    for i in 0..10 {
        network.run(TICK + 10);
        let name = format!("Trader {i}");
        let trader = find_by_name(&mut network.client(FIRST).app, &name);
        move_to_position(network.client(FIRST), &name, Vec2::new(0.0, 250.0));
        network.run(max_delay);
        assert!(!is_idle(&network.client(FIRST).app, trader), "{name}");
    }
}

/// The UI shows what something is going to look like for as long as that's the case.
#[rstest]
#[case::host(None)]
#[case::client(Some(FIRST))]
fn commands_are_pending_until_they_are_executed(#[case] client: Option<u64>) {
    let quality = Quality {
        latency: 150,
        jitter: 50,
        lost_packets: 5,
    };
    let mut network = create_network(quality, &[FIRST, SECOND]);
    let target = Vec2::new(0.0, 250.0);
    let mut sent = Vec::new();
    for i in 0..6 {
        // Those of somebody else don't count
        move_to_position(network.client(SECOND), &format!("Trader {}", i + 3), target);
        let player = match client {
            Some(id) => network.client(id),
            None => &mut network.host,
        };
        if i < 3 {
            let name = format!("Trader {i}");
            let command = move_to_position(player, &name, target);
            assert!(player.is_pending(command));
            sent.push((find_by_name(&mut player.app, &name), command));
        }

        for _ in 0..250 {
            network.run(1);
            let player = client.map_or(&network.host, |id| &network.clients[&id]);
            for (ship, command) in &sent {
                let queue = get::<TaskQueue>(&player.app, *ship);
                let has_task = queue.iter().next().is_some();
                assert_eq!(!has_task, player.is_pending(*command));
            }
        }
    }
    let player = client.map_or(&network.host, |id| &network.clients[&id]);
    assert!(sent.iter().all(|(_, command)| !player.is_pending(*command)));
}

#[test]
fn everything_stands_still_while_somebody_joins() {
    let quality = Quality {
        latency: 1000,
        ..Quality::PERFECT
    };
    let mut network = create_network(quality, &[FIRST]);
    // The host doesn't know about it for the first second
    network.join(SECOND, create_other_universe());
    network.run(1100);
    let tick = network.host.tick();

    // The universe needs another one to get there, and so does the answer
    network.run(1800);
    assert_eq!(tick, network.host.tick());
    assert_eq!(tick, network.client(FIRST).tick());
    for player in [&network.host, &network.clients[&FIRST]] {
        let players = player.players();
        let states: Vec<_> = players.joined.iter().map(|x| (x.id, x.state)).collect();
        assert_eq!(
            [(FIRST, PlayerState::Plays), (SECOND, PlayerState::Joins)],
            *states
        );
        let waiting_for: Vec<_> = players.waiting_for().map(|x| x.id).collect();
        assert_eq!([SECOND], *waiting_for);
    }

    // Everyone is told that it continues
    network.wait_for_clients();
}

/// Everybody is able to pause the game, and it stops in the same tick for all of them.
#[rstest]
#[case::by_the_host(None)]
#[case::by_a_client(Some(FIRST))]
fn everybody_pauses_at_the_same_time(#[case] client: Option<u64>) {
    let quality = Quality {
        latency: 120,
        jitter: 50,
        lost_packets: 0,
    };
    let mut network = create_network(quality, &[FIRST, SECOND]);
    let set_paused = |network: &mut Network, is_paused: bool| {
        let player = match client {
            Some(id) => network.client(id),
            None => &mut network.host,
        };
        player.send(PlayerCommand::SetPaused(is_paused));
        network.run(10 * TICK);
        let name = client.map_or("Host", |_| "Friend");
        for player in network.clients.values().chain([&network.host]) {
            assert_eq!(is_paused, player.is_paused());
            let paused_by = player.players().paused_by.as_deref();
            assert_eq!(is_paused.then_some(name), paused_by);
        }
    };

    set_paused(&mut network, true);
    let tick = network.host.tick();
    let target = Vec2::new(0.0, 250.0);
    move_to_position(&mut network.host, "Trader 0", target);
    move_to_position(network.client(SECOND), "Trader 1", target);
    network.run(20 * TICK);
    assert_eq!(tick, network.host.tick());
    for client in network.clients.values() {
        assert_eq!(tick, client.tick());
    }

    set_paused(&mut network, false);
    network.run(300 * TICK);
    for player in network.clients.values_mut().chain([&mut network.host]) {
        assert!(player.tick() > tick + 200);
        assert_has_moved_to(player, "Trader 0", target);
        assert_has_moved_to(player, "Trader 1", target);
    }
    for client in network.clients.values() {
        assert!(assert_same_universe(&network.host, client, tick) > 20);
    }
}

/// Whatever has been executed before that is already part of the universe, and must not happen again.
#[test]
fn hosting_can_start_at_any_time() {
    let mut player = Player::new(create_universe(), 0);
    player.set_frame_time(TICK);
    let target = Vec2::new(0.0, 250.0);
    run_ticks(&mut player.app, 10);
    // There's one last tick before the game stops
    player.send(PlayerCommand::SetPaused(true));
    move_to_position(&mut player, "Trader 0", target);
    run_ticks(&mut player.app, 5);
    assert!(player.is_paused());
    let trader = find_by_name(&mut player.app, "Trader 0");
    assert!(!is_idle(&player.app, trader));

    let mut network = Network::new(player.app, Quality::PERFECT);
    network.join(FIRST, create_other_universe());
    network.run(10 * TICK);
    let tick = network.client(FIRST).tick();
    network.host.send(PlayerCommand::SetPaused(false));
    network.run(200 * TICK);

    let client = network.client(FIRST);
    assert_has_moved_to(client, "Trader 0", target);
    assert_eq!(2, client.loaded_universes());
    assert!(assert_same_universe(&network.host, &network.clients[&FIRST], tick) > 10);
}

#[test]
fn paused_games_can_be_joined() {
    let mut network = Network::new(create_universe(), Quality::PERFECT);
    let target = Vec2::new(0.0, 250.0);
    move_to_position(&mut network.host, "Trader 0", target);
    network.run(10 * TICK);
    network.host.send(PlayerCommand::SetPaused(true));
    network.run(TICK);
    let tick = network.host.tick();
    move_to_position(&mut network.host, "Trader 1", target);

    network.join(FIRST, create_other_universe());
    network.run(20 * TICK);
    assert!(network.client(FIRST).is_paused());
    let players = network.client(FIRST).players();
    assert_eq!(Some("Host"), players.paused_by.as_deref());
    assert_eq!(tick, network.client(FIRST).tick());

    network.client(FIRST).send(PlayerCommand::SetPaused(false));
    network.run(300 * TICK);
    assert!(!network.host.is_paused());
    for name in ["Trader 0", "Trader 1"] {
        assert_has_moved_to(network.client(FIRST), name, target);
    }
    assert!(assert_same_universe(&network.host, &network.clients[&FIRST], tick) > 20);
}

#[rstest]
fn games_can_be_joined_from_within_the_main_menu(#[values(true, false)] is_paused: bool) {
    let quality = Quality {
        latency: 50,
        jitter: 20,
        lost_packets: 1,
    };
    let mut network = Network::new(create_universe(), quality);
    network.run(10 * TICK);
    if is_paused {
        network.host.send(PlayerCommand::SetPaused(true));
    }
    network.join(FIRST, create_main_menu());
    network.wait_for_clients();
    let client = network.client(FIRST);
    assert_eq!(2, client.loaded_universes());
    assert_eq!(is_paused, client.is_paused());

    let start = network.host.tick();
    network.client(FIRST).send(PlayerCommand::SetPaused(false));
    let target = Vec2::new(0.0, 250.0);
    move_to_position(network.client(FIRST), "Trader 0", target);
    network.run(200 * TICK);
    for player in network.clients.values_mut().chain([&mut network.host]) {
        assert_has_moved_to(player, "Trader 0", target);
    }
    let client = &network.clients[&FIRST];
    assert!(assert_same_universe(&network.host, client, start) > 10);
}

/// Something like that must never happen, but it's going to happen anyway.
#[test]
fn differences_are_noticed_and_repaired() {
    let quality = Quality {
        latency: 80,
        ..Quality::PERFECT
    };
    let mut network = create_network(quality, &[FIRST, SECOND]);
    let directory = TestDirectory::new("out_of_sync", &mut network.client(FIRST).app);

    let app = &mut network.client(FIRST).app;
    let trader = find_by_name(app, "Trader 3");
    let id = ship(app, "Trader 3");
    let mut position = app.world_mut().get_mut::<SectorPosition>(trader).unwrap();
    position.local_position.x += 0.001;

    network.run(50 * TICK);
    let start = network.host.tick();
    network.run(50 * TICK);
    for client in network.clients.values() {
        assert!(assert_same_universe(&network.host, client, start) > 3);
    }

    let [ours, host] = ["client", "host"].map(|name| {
        let path = directory.0.join(name).with_extension("ron");
        let data: UniverseSaveData = save_file::read(&path).unwrap();
        let ship = data.ships.iter().find(|x| x.id == id).cloned().unwrap();
        (data, ship.position.local_position)
    });
    assert_eq!(ours.0.session.tick, host.0.session.tick);
    assert_ne!(ours.1, host.1);
}

#[test]
fn everyone_follows_if_the_host_loads_something_else() {
    let mut network = create_network(Quality::PERFECT, &[FIRST, SECOND]);
    let save = create_snapshot(network.host.app.world_mut());
    let target = Vec2::new(0.0, 250.0);
    move_to_position(network.client(FIRST), "Trader 0", target);
    network.run(200 * TICK);
    assert_has_moved_to(&mut network.host, "Trader 0", target);

    let saved_tick = save.session.tick;
    let tick = network.host.tick();
    load_universe(network.host.app.world_mut(), save);
    network.run(30 * TICK);
    for player in network.clients.values().chain([&network.host]) {
        assert!((saved_tick + 1..tick).contains(&player.tick()));
    }
    for player in network.clients.values_mut() {
        let trader = find_by_name(&mut player.app, "Trader 0");
        let position = position_of(&player.app, trader).local_position;
        assert_eq!(Vec2::new(0.0, 50.0), position);
    }
    for client in network.clients.values() {
        assert!(assert_same_universe(&network.host, client, saved_tick + 1) > 1);
    }
}

#[test]
fn losing_the_connection_only_affects_one_player() {
    let mut network = create_network(Quality::PERFECT, &[FIRST, SECOND]);
    network.disconnect(FIRST);
    network.run(10 * TICK);

    let client = network.client(FIRST);
    assert!(!client.is_client());
    assert!(client.is_paused());
    let tick = client.tick();
    assert!(network.host.tick() > tick + 5);
    assert!(network.client(SECOND).tick() > tick + 5);

    // They might want to continue on their own
    let client = network.client(FIRST);
    client.send(PlayerCommand::SetPaused(false));
    let target = Vec2::new(0.0, 250.0);
    move_to_position(client, "Trader 0", target);
    network.run(200 * TICK);
    let client = network.client(FIRST);
    assert!(client.tick() > tick + 150);
    assert_has_moved_to(client, "Trader 0", target);
}

/// In the end, that person would have to wait for minutes until something happens.
#[test]
fn everyone_waits_for_slow_computers() {
    let mut network = create_network(Quality::PERFECT, &[FIRST, SECOND]);
    // A single frame every two seconds can't be more than 250 milliseconds of virtual time
    network.client(FIRST).set_frame_time(2000);
    let start = network.host.tick();
    network.run(600 * TICK);

    let ticks = network.host.tick() - start;
    assert!((50..500).contains(&ticks), "{ticks}");
    let delay = network.host.tick() - network.client(FIRST).tick();
    assert!(delay < 60, "{delay}");

    // Players would like to know who that is, but nobody could read it if it changed all the time
    for _ in 0..100 {
        network.run(TICK);
        for player in [&network.host, &network.clients[&SECOND]] {
            let waiting_for: Vec<_> = player.players().waiting_for().collect();
            assert!(
                matches!(*waiting_for, [x] if x.id == FIRST && x.state == PlayerState::FallsBehind),
                "{waiting_for:?}"
            );
        }
    }

    let client = network.client(FIRST);
    client.set_frame_time(MILLISECONDS_PER_FRAME);
    network.run(100 * TICK);
    let delay = network.host.tick() - network.client(FIRST).tick();
    assert!(delay <= 4, "{delay}");
    assert_eq!(0, network.host.players().waiting_for().count());
}

#[test]
fn everyone_knows_about_each_other() {
    let quality = Quality {
        latency: 100,
        ..Quality::PERFECT
    };
    let mut network = Network::new(create_universe(), quality);
    // They are sorted by when they join
    for id in [SECOND, FIRST] {
        network.join(id, create_other_universe());
        network.wait_for_clients();
    }
    let mut other_app = create_other_universe();
    set_name(&mut other_app, " Cleo\n");
    network.join(3, other_app);
    network.wait_for_clients();
    network.run(20 * TICK);

    let own_ids = [(None, &network.host)].into_iter();
    let clients = network.clients.iter().map(|(id, x)| (Some(*id), x));
    for (own_id, player) in own_ids.chain(clients) {
        let players = player.players();
        assert_eq!(own_id, players.own_id);
        assert_eq!("Host", players.host);
        assert_eq!(None, players.paused_by);
        let joined: Vec<_> = players
            .joined
            .iter()
            .map(|x| (x.id, x.name.as_str(), x.state))
            .collect();
        assert_eq!(
            [
                (SECOND, "Friend", PlayerState::Plays),
                (FIRST, "Friend (2)", PlayerState::Plays),
                (3, "Cleo", PlayerState::Plays),
            ],
            *joined
        );
        // There and back again, and both of them only answer once per frame
        for JoinedPlayer { latency, .. } in &players.joined {
            let latency = latency.unwrap() as u64;
            let expected = 200..=200 + 3 * MILLISECONDS_PER_FRAME;
            assert!(expected.contains(&latency), "{latency}");
        }
    }
}

/// That's what the list of players is for.
#[test]
fn nobody_waits_for_somebody_who_has_been_removed() {
    let mut network = create_network(Quality::PERFECT, &[FIRST, SECOND]);
    // Doesn't even notice that it isn't a part of this anymore
    network.client(FIRST).set_frame_time(1_000_000);
    network.run(100 * TICK);
    let tick = network.host.tick();
    network.run(50 * TICK);
    assert_eq!(tick, network.host.tick());

    let connected = |network: &Network| {
        let server = network.host.app.world().resource::<RenetServer>();
        server.connected_clients()
    };
    Host::remove_player(network.host.app.world_mut(), FIRST);
    network.run(50 * TICK);
    assert!(network.host.tick() > tick + 45);
    let joined = &network.clients[&SECOND].players().joined;
    assert!(matches!(**joined, [JoinedPlayer { id: SECOND, .. }]));
    assert_eq!(2, connected(&network));

    // Somebody else might need the space
    network.run(100 * TICK);
    assert_eq!(1, connected(&network));
    assert!(assert_same_universe(&network.host, &network.clients[&SECOND], tick) > 5);
}

#[test]
fn nonsense_does_not_crash_the_game() {
    let mut network = create_network(Quality::PERFECT, &[FIRST, SECOND]);
    let nonsense = vec![250_u8; 100];
    let world = network.client(FIRST).app.world_mut();
    let mut connection = world.resource_mut::<RenetClient>();
    connection.send_message(DefaultChannel::ReliableOrdered, nonsense.clone());
    network.run(10 * TICK);
    let server = network.host.app.world().resource::<RenetServer>();
    assert!(!server.is_connected(FIRST));
    assert!(server.is_connected(SECOND));

    let mut server = network.host.app.world_mut().resource_mut::<RenetServer>();
    server.send_message(SECOND, DefaultChannel::ReliableOrdered, nonsense);
    network.run(10 * TICK);
    assert!(!network.client(SECOND).is_client());
}

/// Nobody tells the others what's left of a ship, so everyone has to come up with the same crates on their own.
#[test]
fn everyone_finds_the_same_crates() {
    const METALS: ItemId = REFINED_METALS_ITEM_ID;
    let mut host = create_universe();
    for i in 0..2 {
        let trader = find_by_name(&mut host, &format!("Trader {i}"));
        set_storage_space(&mut host, trader, METALS, 1_000);
        give(&mut host, trader, METALS, 1_000);
    }
    let mut network = Network::new(host, Quality::PERFECT);
    network.join(FIRST, create_other_universe());
    network.wait_for_clients();
    let start = network.host.tick();

    let destroyed_ship = ship(&mut network.host.app, "Trader 0");
    let command = PlayerCommand::DestroyShip {
        ship: destroyed_ship,
    };
    network.host.send(command);
    let client = network.client(FIRST);
    let emptied_ship = ship(&mut client.app, "Trader 1");
    client.send(PlayerCommand::JettisonCargo { ship: emptied_ship });
    network.run(20 * TICK);

    let crates = |player: &mut Player| {
        let world = player.app.world_mut();
        let mut crates = world.query::<(&CargoCrate, &Inventory)>();
        let mut crates: Vec<_> = (crates.iter(world))
            .map(|(x, y)| (x.id(), y.available_right_now(&METALS)))
            .collect();
        crates.sort_unstable();
        crates
    };
    let expected = crates(&mut network.host);
    let total: u32 = expected.iter().map(|x| x.1).sum();
    assert!((1_001..=1_510).contains(&total), "{expected:?}");
    assert_eq!(expected, crates(network.client(FIRST)));

    network.run(200 * TICK);
    let client = &network.clients[&FIRST];
    assert!(assert_same_universe(&network.host, client, start) > 10);
    assert_eq!(2, client.loaded_universes());
}
