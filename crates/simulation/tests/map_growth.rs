//! There's nothing behind a gate until somebody opens it for the first time.

mod helpers;

use bevy::ecs::system::SystemState;
use bevy::prelude::{App, Entity, With};
use common::commands::{OpenGateCommand, TaskInsertionMode};
use common::components::{
    Asteroid, ClosedGate, Gate, GateConnection, GateExit, Owner, Sector, SectorContents,
    UnexploredGate,
};
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::types::entity_id_map::{GateIdMap, GeneratorIdMap, SectorIdMap};
use common::types::entity_wrappers::GateEntity;
use common::types::map_settings::{GateFrequency, MapSettings, Percentage, SectorShares};
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentAsteroidId, PersistentFactionId, PersistentGateId,
};
use common::types::ship_tasks::{MoveToSector, TransferItems};
use common::types::universe_seed::UniverseSeed;
use economy::{BuyOrders, ExchangeWareData, Inventory, TradeOrder};
use game_data::{
    COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID, ItemId,
    REFINED_METALS_ITEM_ID as METALS,
};
use helpers::*;
use hexx::Hex;
use map_generation::{CurrentMap, SectorKind};
use persistence::data::{ShipBehaviorSaveData, UnexploredGateSaveData};
use rstest::rstest;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use universe_builder::gate_builder::closed_gate;

/// Next to [LEFT_SECTOR] and [RIGHT_SECTOR], both of which have a gate that leads there.
const TOP_SECTOR: Hex = Hex::new(0, 1);
const REQUIRED: u32 = 120;
/// There's nothing but empty space around [TOP_SECTOR] on this map, so it doesn't belong to a cluster. Otherwise, the other
/// sectors of that one would show up as well.
const SEED_WITHOUT_TOP_SECTOR: u64 = 1;

/// Creates two connected sectors with a transporter in each of them, and returns their unexplored gates as well.
fn create_universe() -> (App, [Entity; 2]) {
    let mut universe = create_test_app();
    universe.insert_resource(UniverseSeed::from_seed(SEED_WITHOUT_TOP_SECTOR));
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    let gate_pairs = &mut universe.gate_pairs;
    gate_pairs.add(left(300.0, 0.0), right(-300.0, 0.0));

    let gates = [left(100.0, 300.0), right(-100.0, 300.0)].map(|position| {
        let id = PersistentGateId::next();
        universe.unexplored_gates.push(UnexploredGateSaveData {
            gate: closed_gate(id, position, [(METALS, REQUIRED)]),
            leads_to: TOP_SECTOR,
            leads_to_name: "Top".into(),
            leads_to_position: TOP_SECTOR.into(),
        });
        id
    });

    for (name, position) in [
        ("Left Ship", left(50.0, 0.0)),
        ("Right Ship", right(0.0, 0.0)),
    ] {
        let config = MOCK_TRANSPORT_SHIP_CONFIG_ID;
        universe.add_ship(config, position, name, ShipBehaviorSaveData::HoldPosition);
    }
    let app = universe.build();
    let gate_ids = app.world().resource::<GateIdMap>();
    let gates = gates.map(|x| (*gate_ids.get_entity(&x).unwrap()).into());
    (app, gates)
}

/// Whether there's enough inside of the gates is up to the command of the player, so that doesn't matter here.
fn open(app: &mut App, gates: &[Entity]) {
    let faction = PersistentFactionId::next();
    for gate in gates {
        let gate = GateEntity::from(*gate);
        app.world_mut()
            .write_message(OpenGateCommand { gate, faction });
    }
    run_ticks(app, 1);
}

fn coordinate_of(app: &App, gate: Entity) -> Hex {
    get::<Sector>(app, sector_of(app, gate)).coordinate
}

/// Leaves out everyone whose sector wasn't explored yet.
fn exit_of(app: &App, gate: Entity) -> Option<Entity> {
    let exit = app.world().get::<GateExit>(gate);
    exit.map(|x| x.gate().into())
}

fn is_closed(app: &App, gate: Entity) -> bool {
    app.world().get::<ClosedGate>(gate).is_some()
}

fn gates_in(app: &App, sector: Entity) -> Vec<Entity> {
    let gates = app.world().get::<SectorContents<Gate>>(sector);
    let gates = gates.into_iter().flat_map(|x| x.iter());
    gates.map(Entity::from).collect()
}

fn all_unexplored_gates(app: &mut App) -> BTreeMap<PersistentGateId, (Entity, Hex)> {
    let world = app.world_mut();
    let mut gates = world.query::<(Entity, &Gate, &UnexploredGate)>();
    gates
        .iter(world)
        .map(|(entity, gate, unexplored)| (gate.id(), (entity, unexplored.leads_to)))
        .collect()
}

/// Everything that's supposed to be there as soon as somebody gets to this sector.
fn cluster_of(app: &mut App, sector: Hex) -> Vec<Hex> {
    let world = app.world_mut();
    let mut map = SystemState::<CurrentMap>::new(world);
    let map = map.get(world).unwrap();
    map.generator().cluster_of(sector)
}

fn kind_of(app: &mut App, sector: Hex) -> SectorKind {
    let world = app.world_mut();
    let mut map = SystemState::<CurrentMap>::new(world);
    let map = map.get(world).unwrap();
    map.generator().kind_of(sector)
}

fn goods_to_open(app: &mut App, from: Hex, to: Hex) -> BTreeMap<ItemId, u32> {
    let world = app.world_mut();
    let mut map = SystemState::<CurrentMap>::new(world);
    let map = map.get(world).unwrap();
    let goods = map.generator().goods_to_open(from, to);
    goods.into_iter().flatten().collect()
}

fn fly_to(app: &mut App, ship: Entity, sector: Hex) {
    let sector = find_sector(app, sector);
    let task = MoveToSector {
        sector: sector.into(),
    };
    command(app, ship, task, TaskInsertionMode::Append);
    run_until(app, 1000, "the ship to arrive", |app| {
        is_idle(app, ship) && sector_of(app, ship) == sector
    });
}

#[test]
fn opening_a_gate_creates_the_sector_behind_it() {
    let (mut app, [gate, _]) = create_universe();
    run_ticks(&mut app, 10);
    assert_eq!(2, count::<With<Sector>>(&mut app));
    assert_eq!(vec![TOP_SECTOR], cluster_of(&mut app, TOP_SECTOR));

    open(&mut app, &[gate]);
    assert_eq!(3, count::<With<Sector>>(&mut app));
    let exit = exit_of(&app, gate).unwrap();
    assert_eq!(TOP_SECTOR, coordinate_of(&app, exit));
    assert_eq!(Some(gate), exit_of(&app, exit));
    assert!(!is_closed(&app, gate) && !is_closed(&app, exit));
    assert!(app.world().get::<UnexploredGate>(gate).is_none());

    let ship = find_by_name(&mut app, "Left Ship");
    fly_to(&mut app, ship, TOP_SECTOR);
    fly_to(&mut app, ship, RIGHT_SECTOR);
}

/// Players only have to open the gates between clusters, all the others don't need anything.
#[test]
fn entire_clusters_are_created_at_once() {
    let mut app = create_test_app()
        .with_random_map(42, PersistentFactionId::next())
        .build();
    let mut largest = 0;
    for _ in 0..5 {
        let (_, (gate, coordinate)) = all_unexplored_gates(&mut app).pop_first().unwrap();
        let sectors_before = count::<With<Sector>>(&mut app);
        open(&mut app, &[gate]);

        let cluster = cluster_of(&mut app, coordinate);
        largest = largest.max(cluster.len());
        assert_eq!(
            sectors_before + cluster.len(),
            count::<With<Sector>>(&mut app)
        );
        let generators = app.world().resource::<GeneratorIdMap>();
        assert!((cluster.iter()).all(|x| generators.get_entity(x).is_some()));

        let mut reachable = BTreeSet::from([coordinate.to_array()]);
        for _ in &cluster {
            for sector in &cluster {
                if reachable.contains(&sector.to_array()) {
                    let sector = find_sector(&mut app, *sector);
                    let gates = gates_in(&app, sector).into_iter();
                    let open_gates = gates.filter(|x| !is_closed(&app, *x));
                    let exits = open_gates.map(|x| exit_of(&app, x).unwrap());
                    reachable.extend(exits.map(|x| coordinate_of(&app, x).to_array()));
                }
            }
        }
        assert!(cluster.iter().all(|x| reachable.contains(&x.to_array())));
    }
    assert!(largest >= 4);
}

/// Otherwise nobody would be able to claim it.
#[test]
fn generators_of_new_sectors_need_energy_cells() {
    let (mut app, [gate, _]) = create_universe();
    open(&mut app, &[gate]);

    let world = app.world();
    let generators = world.resource::<GeneratorIdMap>();
    let [old, new] =
        [LEFT_SECTOR, TOP_SECTOR].map(|x| Entity::from(*generators.get_entity(&x).unwrap()));
    let requested = |generator| {
        let orders = &get::<BuyOrders>(&app, generator).orders()[&ENERGY_CELL_ITEM_ID];
        (get::<Inventory>(&app, generator).capacity(), orders.amount)
    };
    assert!(requested(new).0 > 0);
    assert_eq!(requested(old), requested(new));
    assert!(world.get::<Owner>(new).is_none());
}

/// Whoever is about to open it doesn't lose anything just because somebody else has found another way.
#[test]
fn other_gates_that_lead_there_stay_closed() {
    let (mut app, [opened_gate, other_gate]) = create_universe();
    give(&mut app, other_gate, METALS, 50);
    let ship = find_by_name(&mut app, "Right Ship");
    give(&mut app, ship, METALS, REQUIRED - 50);
    let data = ExchangeWareData::Sell(METALS, REQUIRED - 50);
    let task = TransferItems::new(GateEntity::from(other_gate).into(), data);
    command(&mut app, ship, task, TaskInsertionMode::Append);
    run_ticks(&mut app, 1);

    open(&mut app, &[opened_gate]);
    let exit = exit_of(&app, other_gate).unwrap();
    assert_eq!(TOP_SECTOR, coordinate_of(&app, exit));
    assert!(is_closed(&app, other_gate) && is_closed(&app, exit));
    assert!(app.world().get::<UnexploredGate>(other_gate).is_none());

    run_until(&mut app, 1000, "the ship to arrive", |app| {
        stored(app, other_gate, METALS) == REQUIRED
    });
    open(&mut app, &[other_gate]);
    assert!(!is_closed(&app, other_gate) && !is_closed(&app, exit));
    assert_eq!(3, count::<With<Sector>>(&mut app));
}

#[test]
fn gates_that_lead_to_the_same_sector_can_be_opened_at_once() {
    let (mut app, gates) = create_universe();
    open(&mut app, &gates);
    assert_eq!(3, count::<With<Sector>>(&mut app));
    for gate in gates {
        let exit = exit_of(&app, gate).unwrap();
        assert_eq!(TOP_SECTOR, coordinate_of(&app, exit));
        assert!(!is_closed(&app, gate) && !is_closed(&app, exit));
    }
}

/// When they leave the sector depends on when it was created, otherwise all of them would do that right away.
#[test]
fn asteroids_stay_in_new_sectors() {
    let mut app = create_test_app()
        .with_random_map(42, PersistentFactionId::next())
        .build();
    run_ticks(&mut app, 3000);

    let sector = open_gate_to(&mut app, SectorKind::AsteroidField);
    let asteroids_in = |app: &App| get::<SectorContents<Asteroid>>(app, sector).iter().count();
    let asteroids = asteroids_in(&app);
    assert!(asteroids >= 100);
    run_ticks(&mut app, 100);
    assert!(asteroids_in(&app) > asteroids * 9 / 10);
}

/// Nobody remembers what was there at the start, so all of it has to be used again for every new sector.
#[test]
fn new_sectors_follow_the_settings() {
    let mut universe = create_test_app().with_random_map(42, PersistentFactionId::next());
    let mut settings = MapSettings {
        sectors: SectorShares {
            asteroid_fields: 1,
            star_systems: 0,
            empty: 0,
        },
        gate_cost: Percentage(50),
        ..Default::default()
    };
    let frequencies = [
        (IRON_ORE_ITEM_ID, 0),
        (COPPER_ORE_ITEM_ID, 0),
        (ItemId::from_name("cobalt_ore_item"), 0),
        (ItemId::from_name("ice_item"), 0),
        (CRYSTAL_ORE_ITEM_ID, 100),
    ];
    for (ore, frequency) in frequencies {
        let settings = settings.ores.entry(ore).or_default();
        settings.frequency = Percentage(frequency);
        settings.richness = Percentage(1000);
    }
    universe.insert_resource(settings);
    let mut app = universe.build();

    for _ in 0..5 {
        let (_, (gate, coordinate)) = all_unexplored_gates(&mut app).pop_last().unwrap();
        open(&mut app, &[gate]);
        // There's always a star in the largest one
        let cluster = cluster_of(&mut app, coordinate).into_iter();
        let fields = cluster.filter(|x| kind_of(&mut app, *x) == SectorKind::AsteroidField);
        let field = fields.last().unwrap();
        let sector = find_sector(&mut app, field);
        let asteroids = get::<SectorContents<Asteroid>>(&app, sector);
        assert!(asteroids.iter().count() >= 100);
        for asteroid in asteroids.iter() {
            let asteroid = get::<Asteroid>(&app, asteroid.into());
            assert_eq!(CRYSTAL_ORE_ITEM_ID, asteroid.ore_item_id);
            assert!(asteroid.ore_max >= 300);
        }

        let sector = find_sector(&mut app, coordinate);
        for gate in gates_in(&app, sector) {
            if is_closed(&app, gate) {
                let leads_to = get::<UnexploredGate>(&app, gate).leads_to;
                let expected = goods_to_open(&mut app, coordinate, leads_to);
                let actual = &get::<ClosedGate>(&app, gate).required_goods;
                assert_eq!(expected, actual.iter().map(|(k, v)| (*k, *v)).collect());
            }
        }
    }
}

/// Opens gates until there's a sector of this kind behind one of them.
fn open_gate_to(app: &mut App, kind: SectorKind) -> Entity {
    for _ in 0..20 {
        let (_, (gate, coordinate)) = all_unexplored_gates(app).pop_first().unwrap();
        let is_right_kind = kind_of(app, coordinate) == kind;
        open(app, &[gate]);
        if is_right_kind {
            return find_sector(app, coordinate);
        }
    }
    panic!("There's no {kind:?} anywhere close to the start");
}

/// No matter in which order gates are opened, the result has to be the map that belongs to this seed.
#[rstest]
#[case::as_few_gates_as_possible(0)]
#[case::normal(25)]
#[case::as_many_gates_as_possible(100)]
fn the_map_never_ends(#[case] gate_frequency: u32, #[values(1, 2, 3)] seed: u64) {
    let mut universe = create_test_app().with_random_map(seed, PersistentFactionId::next());
    universe.insert_resource(MapSettings {
        gate_frequency: GateFrequency(Percentage(gate_frequency)),
        ..Default::default()
    });
    let mut app = universe.build();

    let mut has_opened_several_at_once = false;
    for i in 0..20 {
        let gates: Vec<_> = all_unexplored_gates(&mut app).into_values().collect();
        assert!(!gates.is_empty());
        let (_, coordinate) = gates[i * 7 % gates.len()];
        // They don't have to lead to the same sector
        let cluster = cluster_of(&mut app, coordinate);
        let gates = gates.into_iter();
        let gates = gates.filter(|(_, leads_to)| cluster.contains(leads_to));
        let (gates, leads_to): (Vec<_>, Vec<_>) = gates.unzip();
        let amount = if i % 2 == 0 { gates.len() } else { 1 };
        has_opened_several_at_once |= leads_to[..amount].iter().any(|x| *x != leads_to[0]);
        open(&mut app, &gates[..amount]);
        find_sector(&mut app, coordinate);
    }
    assert!(has_opened_several_at_once || gate_frequency < 100);

    let mut map = SystemState::<CurrentMap>::new(app.world_mut());
    let sectors = app.world().resource::<SectorIdMap>().id_to_entity().clone();
    assert!(sectors.len() > 4 + 20);
    for (coordinate, sector) in &sectors {
        let cluster = cluster_of(&mut app, *coordinate);
        assert!(cluster.iter().all(|x| sectors.contains_key(x)));
        let gates = gates_in(&app, (*sector).into());
        let leads_to = |gate: &Entity| match exit_of(&app, *gate) {
            Some(exit) => {
                assert_eq!(Some(*gate), exit_of(&app, exit));
                assert_eq!(is_closed(&app, *gate), is_closed(&app, exit));
                coordinate_of(&app, exit)
            }
            None => {
                assert!(is_closed(&app, *gate));
                let leads_to = get::<UnexploredGate>(&app, *gate).leads_to;
                assert!(!sectors.contains_key(&leads_to));
                leads_to
            }
        };
        let actual: Vec<_> = gates.iter().map(leads_to).collect();
        for (gate, leads_to) in gates.iter().zip(&actual) {
            // Nobody has opened those in the first sector
            let is_first = [*coordinate, *leads_to].contains(&Hex::ZERO);
            assert!(!is_closed(&app, *gate) || is_first || !cluster.contains(leads_to));
        }
        let map = map.get(app.world()).unwrap();
        let planned = map.generator().gates_of(*coordinate);
        assert_eq!(planned.len(), actual.len());
        assert!(planned.iter().all(|x| actual.contains(&x.leads_to)));
    }

    let mut asteroids = app.world_mut().query::<&Asteroid>();
    let ids: Vec<_> = asteroids.iter(app.world()).map(|x| x.id()).collect();
    let unique_ids: HashSet<PersistentAsteroidId> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique_ids.len());
    let connected_gates = count::<With<GateExit>>(&mut app);
    let connections = count::<With<GateConnection>>(&mut app);
    assert_eq!(connected_gates, 2 * connections);
}
