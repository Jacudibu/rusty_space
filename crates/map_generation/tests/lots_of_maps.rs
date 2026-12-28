//! Whatever the random numbers come up with, players need to be able to start there, and everything has to fit.

use bevy::ecs::system::SystemState;
use bevy::prelude::{Vec2, World};
use common::components::SelectableEntity;
use common::constants::{MINIMUM_DISTANCE_BETWEEN_STATIONS, SECTOR_INCIRCLE_RADIUS};
use common::simulation_time::SimulationTimestamp;
use common::types::map_layout::MapLayout;
use common::types::map_settings::{
    CircularConnections, MapSettings, OreSettings, Percentage, SectorShares,
};
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AsteroidData, AsteroidDataId, AsteroidManifest, CRYSTAL_ORE_ITEM_ID, GameData,
    HYDROGEN_ITEM_ID, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemData, ItemId, ItemManifest,
    PriceRange,
};
use hexx::Hex;
use map_generation::{
    CurrentMap, MapGenerator, MapResources, ORBITS, SectorKind, SectorSummary, StartingMap,
    average_gates_per_sector, goods_to_open_a_gate,
};
use persistence::data::{CelestialKindSaveData, SectorSaveData};
use rstest::rstest;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

const NEW_ASTEROID: AsteroidDataId = AsteroidDataId::from_name("new_asteroid");
const NEW_ORE: ItemId = ItemId::from_name("new_ore_item");
const NEW_GAS: ItemId = ItemId::from_name("new_gas_item");

fn create_world(seed: u64) -> World {
    let mut world = World::new();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    GameData::load(&data, &mut world).unwrap();
    world.insert_resource(MapLayout::default());
    world.insert_resource(UniverseSeed::from_seed(seed));
    world.insert_resource(MapSettings::default());
    world
}

/// Calls the given function for lots of different seeds.
fn for_every_map(check: impl FnMut(&MapGenerator, u64)) {
    for_every_map_with(&MapSettings::default(), check);
}

fn for_every_map_with(settings: &MapSettings, mut check: impl FnMut(&MapGenerator, u64)) {
    let mut world = create_world(0);
    let mut state = SystemState::<MapResources>::new(&mut world);
    let resources = state.get(&world).unwrap();
    for seed in 0..200 {
        check(
            &resources.generator(UniverseSeed::from_seed(seed), settings),
            seed,
        );
    }
}

fn with_circular_connections(percentage: u32) -> MapSettings {
    MapSettings {
        circular_connections: CircularConnections(Percentage(percentage)),
        ..Default::default()
    }
}

fn with_ore(ore: ItemId, settings: OreSettings) -> MapSettings {
    MapSettings {
        ores: [(ore, settings)].into(),
        ..Default::default()
    }
}

fn create_sector(map: &MapGenerator, sector: Hex) -> SectorSaveData {
    map.create_sector(sector, SimulationTimestamp::MIN, &mut Default::default())
}

fn create_start(map: &MapGenerator) -> StartingMap {
    map.create_start(PersistentFactionId::next(), &mut Default::default())
}

fn kind_of(sector: &SectorSaveData) -> SectorKind {
    match (&sector.features.asteroids, &sector.features.celestials) {
        (None, None) => SectorKind::Empty,
        (Some(_), None) => SectorKind::AsteroidField,
        (None, Some(_)) => SectorKind::StarSystem,
        (Some(_), Some(_)) => panic!("There shouldn't be asteroids in between the planets"),
    }
}

fn resources_in(sector: &SectorSaveData) -> BTreeSet<ItemId> {
    let features = &sector.features;
    let ores = (features.asteroids.iter()).flat_map(|x| &x.live_asteroids);
    let gases = (features.celestials.iter())
        .flat_map(|x| &x.celestials)
        .filter_map(|x| match &x.kind {
            CelestialKindSaveData::GasGiant { resources } => Some(resources),
            _ => None,
        });
    ores.map(|x| x.ore_item_id)
        .chain(gases.flatten().copied())
        .collect()
}

#[test]
fn every_start_has_all_we_need() {
    for_every_map(|map, seed| {
        let start = create_start(map);

        let resources: BTreeSet<_> = start.sectors.iter().flat_map(resources_in).collect();
        let expected = [IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, HYDROGEN_ITEM_ID];
        assert_eq!(BTreeSet::from(expected), resources, "{seed}");

        let area = map.starting_area();
        let sector = |x| start.sectors.iter().find(|y| y.coordinate == x).unwrap();
        assert_eq!(SectorKind::Empty, kind_of(sector(area.home)));
        assert_eq!(SectorKind::StarSystem, kind_of(sector(area.star_system)));
        assert_eq!(1, area.home.distance_to(area.star_system));
    });
}

#[test]
fn ships_can_reach_the_entire_start_but_nothing_else() {
    for_every_map(|map, seed| {
        let start = create_start(map);
        let sectors: HashSet<_> = start.sectors.iter().map(|x| x.coordinate).collect();

        let mut reachable = HashSet::from([map.starting_area().home]);
        for _ in 0..sectors.len() {
            for pair in &start.gate_pairs {
                assert_eq!(pair.from.closed, pair.to.closed);
                let pair_of_sectors = [&pair.from, &pair.to].map(|x| x.position.sector);
                if pair.from.closed.is_none()
                    && pair_of_sectors.iter().any(|x| reachable.contains(x))
                {
                    reachable.extend(pair_of_sectors);
                }
            }
        }
        assert_eq!(sectors, reachable, "{seed}");

        // Nobody should be stuck behind a single choke point
        assert!(start.unexplored_gates.len() >= 3, "{seed}");
        for unexplored in &start.unexplored_gates {
            assert!(unexplored.gate.closed.is_some());
            assert!(sectors.contains(&unexplored.gate.position.sector));
            assert!(!sectors.contains(&unexplored.leads_to));
        }
    });
}

/// Gates, planets, stations and the generator either stay where they are, or all of them move along their orbits.
#[rstest]
#[case::as_few_gates_as_possible(0)]
#[case::normal(10)]
#[case::as_many_gates_as_possible(100)]
fn everything_fits_into_its_sector(#[case] circular_connections: u32) {
    let settings = with_circular_connections(circular_connections);
    for_every_map_with(&settings, |map, seed| {
        for coordinate in Hex::ZERO.range(3) {
            let sector = create_sector(map, coordinate);
            let gates = map.gates_of(coordinate).into_iter();
            let mut things: Vec<_> = gates
                .map(|x| (x.position.local_position, SelectableEntity::Gate))
                .collect();
            let generator = sector.generator.local_position;
            things.push((generator, SelectableEntity::Generator));
            let free_positions = map.free_positions(coordinate).into_iter();
            things.extend(free_positions.map(|x| (x.local_position, SelectableEntity::Station)));
            let is_moving = sector.features.celestials.is_some();
            if let Some(celestials) = &sector.features.celestials {
                things.extend(celestials.celestials.iter().map(|x| {
                    let kind = match x.kind {
                        CelestialKindSaveData::Star => SelectableEntity::Star,
                        _ => SelectableEntity::Celestial,
                    };
                    (x.local_position, kind)
                }));
            }

            for (i, (position, _)) in things.iter().enumerate() {
                let distance = position.length();
                assert!(distance + MINIMUM_DISTANCE_BETWEEN_STATIONS <= SECTOR_INCIRCLE_RADIUS);
                if is_moving {
                    let mut orbits = [0.0].into_iter().chain(ORBITS);
                    assert!(orbits.any(|x| (x - distance).abs() < 0.01), "{distance}");
                }

                for (other_position, other_kind) in &things[..i] {
                    let min_distance = MINIMUM_DISTANCE_BETWEEN_STATIONS + other_kind.radius();
                    let orbit_distance = (distance - other_position.length()).abs();
                    let can_get_closer = is_moving && orbit_distance > 0.01;
                    let distance = if can_get_closer {
                        orbit_distance
                    } else {
                        position.distance(*other_position)
                    };
                    assert!(
                        distance >= min_distance,
                        "Something is only {distance} away from something else in {coordinate:?} ({seed})"
                    );
                }
            }
        }
    });
}

fn gates_of(sector: Hex, map: &MapGenerator) -> Vec<Hex> {
    map.connected_neighbors(sector).collect()
}

#[test]
fn both_sides_agree_on_gates() {
    for_every_map(|map, seed| {
        for sector in Hex::ZERO.range(6) {
            for neighbor in gates_of(sector, map) {
                assert!(
                    gates_of(neighbor, map).contains(&sector),
                    "{seed} {sector:?}"
                );
            }
        }
    });
}

/// The way there never leads further away from the start than the sector itself, so looking at a part of the map is enough.
#[rstest]
#[case::only_branches(0)]
#[case::normal(10)]
#[case::everything_is_connected(100)]
fn there_is_a_way_to_every_sector(#[case] circular_connections: u32) {
    const RADIUS: u32 = 8;
    let settings = with_circular_connections(circular_connections);
    for_every_map_with(&settings, |map, seed| {
        let mut found = HashSet::from([Hex::ZERO]);
        let mut open = VecDeque::from([Hex::ZERO]);
        while let Some(sector) = open.pop_front() {
            for neighbor in gates_of(sector, map) {
                if neighbor.ulength() <= RADIUS && found.insert(neighbor) {
                    open.push_back(neighbor);
                }
            }
        }
        assert_eq!(Hex::ZERO.range(RADIUS).count(), found.len(), "{seed}");
    });
}

/// How many sectors have which amount of gates, going up to 1.0.
///
/// They are far away from the start: All ways lead there, so there are a few more gates around it.
fn shares_of_gates(settings: &MapSettings) -> [f64; 7] {
    let mut sectors_with_gates = [0; 7];
    for_every_map_with(settings, |map, _| {
        for sector in Hex::ZERO.ring(20) {
            sectors_with_gates[gates_of(sector, map).len()] += 1;
        }
    });
    let total: i32 = sectors_with_gates.iter().sum();
    sectors_with_gates.map(|x| f64::from(x) / f64::from(total))
}

/// There need to be choke points, dead ends, and sectors with lots of ways to choose from.
#[test]
fn amount_of_gates_varies() {
    let shares = shares_of_gates(&MapSettings::default());
    assert_eq!(0.0, shares[0]);
    assert!((0.1..0.3).contains(&shares[1]), "{shares:?}");
    assert!((0.2..0.4).contains(&shares[2]), "{shares:?}");
    assert!((0.2..0.4).contains(&shares[3]), "{shares:?}");
    assert!(shares[5] + shares[6] > 0.01, "{shares:?}");
}

#[rstest]
#[case::only_branches(0, 2.0)]
#[case::normal(10, 2.4)]
#[case::half_of_them(50, 4.0)]
#[case::everything_is_connected(100, 6.0)]
fn circular_connections_add_more_gates(#[case] percentage: u32, #[case] expected: f64) {
    let settings = with_circular_connections(percentage);
    let promised = average_gates_per_sector(settings.circular_connections);
    assert_eq!(expected, promised);

    let shares = shares_of_gates(&settings).into_iter().enumerate();
    let average: f64 = shares.map(|(gates, share)| gates as f64 * share).sum();
    assert!((average - promised).abs() < 0.1, "{average}");
}

/// Without any circular connections, going around in a circle has to be impossible.
#[test]
fn maps_with_nothing_but_branches_do_not_have_any_loops() {
    const RADIUS: u32 = 6;
    for_every_map_with(&with_circular_connections(0), |map, seed| {
        let start = map.starting_area().sectors();
        let gates: usize = Hex::ZERO
            .range(RADIUS)
            .map(|x| {
                let gates = gates_of(x, map).into_iter();
                gates.filter(|x| x.ulength() <= RADIUS).count()
            })
            .sum();
        let sectors = Hex::ZERO.range(RADIUS).count();
        // The start has its own connections, some of which might be on top of the regular ones
        let loops = gates / 2 + 1 - sectors;
        assert!(loops < start.len(), "{seed}: {loops}");
    });
}

#[test]
fn players_decide_what_a_gate_costs() {
    let normal = goods_to_open_a_gate(&MapSettings::default());
    for (percentage, factor) in [(100, 1), (200, 2), (1000, 10)] {
        let settings = MapSettings {
            gate_cost: Percentage(percentage),
            ..Default::default()
        };
        let expected = normal
            .map(|(item, amount)| (item, amount * factor))
            .to_vec();
        assert_eq!(expected, goods_to_open_a_gate(&settings));

        for_every_map_with(&settings, |map, _| {
            let start = create_start(map);
            for gate in start.unexplored_gates {
                assert_eq!(expected, gate.gate.closed.unwrap().required_goods);
            }
        });
    }
}

/// Everything around the start, but not the start itself.
fn summaries(settings: &MapSettings) -> Vec<SectorSummary> {
    let mut result = Vec::new();
    for_every_map_with(settings, |map, _| {
        result.extend(Hex::ZERO.ring(5).map(|x| map.summary_of(x)));
    });
    result
}

#[test]
fn players_decide_which_sectors_there_are() {
    let share_of = |asteroid_fields, star_systems, empty, kind| {
        let settings = MapSettings {
            sectors: SectorShares {
                asteroid_fields,
                star_systems,
                empty,
            },
            ..Default::default()
        };
        let sectors = summaries(&settings);
        let matching = sectors.iter().filter(|x| x.kind == kind).count();
        matching as f32 / sectors.len() as f32
    };

    assert_eq!(1.0, share_of(1, 0, 0, SectorKind::AsteroidField));
    assert_eq!(1.0, share_of(0, 1, 0, SectorKind::StarSystem));
    assert_eq!(1.0, share_of(0, 0, 0, SectorKind::Empty));
    // They don't have to add up to 100
    let share = share_of(100, 0, 300, SectorKind::Empty);
    assert!((0.72..0.78).contains(&share), "{share}");
}

#[test]
fn players_decide_how_common_an_ore_is() {
    let fields_with = |frequency| {
        let ore = OreSettings {
            frequency: Percentage(frequency),
            ..Default::default()
        };
        let sectors = summaries(&with_ore(IRON_ORE_ITEM_ID, ore));
        let fields = sectors.iter().filter(|x| !x.asteroids.is_empty());
        let (iron, other): (Vec<_>, Vec<_>) =
            fields.partition(|x| x.asteroids.last().unwrap().0 == IRON_ASTEROID_ID);
        iron.len() as f32 / other.len() as f32
    };
    // Compared to crystals, as that's the only other one
    assert_eq!(0.0, fields_with(0));
    assert!((0.2..0.3).contains(&fields_with(25)));
    assert!((0.9..1.1).contains(&fields_with(100)));
    assert!((3.5..4.5).contains(&fields_with(400)));
}

/// The other ore stays the same, and so does everything else about the map.
#[test]
fn players_decide_how_dense_and_rich_asteroid_fields_are() {
    let normal = MapSettings::default();
    let changed = OreSettings {
        density: Percentage(200),
        richness: Percentage(300),
        ..Default::default()
    };
    let changed = with_ore(IRON_ORE_ITEM_ID, changed);

    let mut fields = 0;
    let mut world = create_world(0);
    let mut state = SystemState::<MapResources>::new(&mut world);
    let resources = state.get(&world).unwrap();
    for seed in (0..5).map(UniverseSeed::from_seed) {
        let [normal, changed] = [&normal, &changed].map(|x| resources.generator(seed, x));
        for sector in Hex::ZERO.range(3) {
            assert_eq!(normal.gates_of(sector), changed.gates_of(sector));
            let [normal, changed] = [&normal, &changed].map(|x| create_sector(x, sector));
            assert_eq!(kind_of(&normal), kind_of(&changed));

            let ores_in = |sector: &SectorSaveData, ore| {
                let asteroids = sector.features.asteroids.iter();
                let asteroids = asteroids.flat_map(|x| &x.live_asteroids);
                let asteroids = asteroids.filter(|x| x.ore_item_id == ore);
                asteroids.map(|x| x.ore_max).collect::<Vec<_>>()
            };
            let [normal_iron, iron] = [&normal, &changed].map(|x| ores_in(x, IRON_ORE_ITEM_ID));
            assert_eq!(normal_iron.len() * 2, iron.len());
            assert!(iron.iter().all(|x| (600..1500).contains(x)));
            assert!(normal_iron.iter().all(|x| (200..500).contains(x)));
            let [normal_crystals, crystals] =
                [&normal, &changed].map(|x| ores_in(x, CRYSTAL_ORE_ITEM_ID).len());
            assert_eq!(normal_crystals, crystals);
            fields += usize::from(!iron.is_empty());
        }
    }
    assert!(fields > 10);
}

/// That's what the preview shows, so players would be disappointed otherwise.
#[test]
fn summaries_are_right() {
    let world = create_world(0);
    let asteroids = world.resource::<AsteroidManifest>();
    for_every_map(|map, _| {
        for coordinate in Hex::ZERO.range(2) {
            let sector = create_sector(map, coordinate);
            let summary = map.summary_of(coordinate);
            assert_eq!(kind_of(&sector), summary.kind);

            let ores = summary
                .asteroids
                .iter()
                .map(|(id, _)| asteroids[id].material);
            let resources: BTreeSet<_> = ores.chain(summary.gases).collect();
            assert_eq!(resources_in(&sector), resources);
            let expected: u32 = summary.asteroids.iter().map(|(_, amount)| amount).sum();
            let actual = sector
                .features
                .asteroids
                .map_or(0, |x| x.live_asteroids.len());
            assert_eq!(expected as usize, actual);
        }
    });
}

#[test]
fn there_is_a_bit_of_everything() {
    let mut kinds: HashMap<_, usize> = HashMap::new();
    let mut resources: HashMap<_, usize> = HashMap::new();
    for_every_map(|map, _| {
        for coordinate in Hex::ZERO.ring(5) {
            let sector = create_sector(map, coordinate);
            // That's what players are told before they get there
            assert_eq!(map.kind_of(coordinate), kind_of(&sector));
            *kinds.entry(kind_of(&sector)).or_default() += 1;
            for resource in resources_in(&sector) {
                *resources.entry(resource).or_default() += 1;
            }
        }
    });

    let total: usize = kinds.values().sum();
    let share = |amount: usize| amount as f32 / total as f32;
    assert!((0.10..0.20).contains(&share(kinds[&SectorKind::Empty])));
    assert!((0.40..0.50).contains(&share(kinds[&SectorKind::AsteroidField])));
    assert!((0.35..0.45).contains(&share(kinds[&SectorKind::StarSystem])));
    for ore in [IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID] {
        assert!((0.2..0.4).contains(&share(resources[&ore])));
    }
    assert!((0.1..0.4).contains(&share(resources[&HYDROGEN_ITEM_ID])));
}

/// There's nothing to change in here if there are more of them in the data files.
#[test]
fn new_resources_can_be_found() {
    let mut world = create_world(42);
    let new_asteroid = AsteroidData {
        name: "New Asteroid".to_string(),
        material: NEW_ORE,
        amount: 0..1,
        sprite: PathBuf::new(),
        sprite_color: Default::default(),
    };
    world.insert_resource(AsteroidManifest::from_iter([(NEW_ASTEROID, new_asteroid)]));
    let new_gas = ItemData {
        name: "New Gas".to_string(),
        icon: PathBuf::new(),
        price: PriceRange::new(1, 10),
        size: 1,
        is_gas: true,
    };
    world.insert_resource(ItemManifest::from_iter([(NEW_GAS, new_gas)]));

    let mut state = SystemState::<CurrentMap>::new(&mut world);
    let map = state.get(&world).unwrap();
    let map = map.generator();
    let sectors = Hex::ZERO.ring(5).map(|x| create_sector(&map, x));
    let resources: BTreeSet<_> = sectors.flat_map(|x| resources_in(&x)).collect();
    assert_eq!(BTreeSet::from([NEW_ORE, NEW_GAS]), resources);
}

/// Ids and timestamps depend on when a sector is created, but nothing else does.
#[test]
fn the_order_does_not_matter() {
    for_every_map(|map, seed| {
        let sector = Hex::new(3, -1);
        let mut ids = NextPersistentIds::default();
        let create = |ids: &mut _| {
            let mut result = map.create_sector(sector, SimulationTimestamp::MIN, ids);
            let asteroids = result.features.asteroids.iter_mut();
            for asteroid in asteroids.flat_map(|x| &mut x.live_asteroids) {
                asteroid.id = NextPersistentIds::default().asteroid();
            }
            let celestials = result.features.celestials.iter_mut();
            for celestial in celestials.flat_map(|x| &mut x.celestials) {
                celestial.id = NextPersistentIds::default().celestial();
                celestial.name.clear();
            }
            result
        };
        let expected = create(&mut ids);
        map.create_sector(Hex::X, SimulationTimestamp::MIN, &mut ids);
        assert_eq!(expected, create(&mut ids), "{seed}");
    });
}

/// Players share seeds with each other. Unless something new was added to the data files, any change in here means that
/// all of them lead to another map.
#[test]
fn seeds_always_lead_to_the_same_map() {
    let mut world = create_world(42);
    let mut state = SystemState::<CurrentMap>::new(&mut world);
    let map = state.get(&world).unwrap();
    let map = map.generator();
    let describe = |sector: Hex| {
        let kind = match map.kind_of(sector) {
            SectorKind::Empty => '-',
            SectorKind::AsteroidField => 'o',
            SectorKind::StarSystem => '*',
        };
        format!("{kind}{}", map.gates_of(sector).len())
    };
    let sectors: Vec<_> = Hex::ZERO.range(2).map(describe).collect();
    let expected = "*2 o2 o4 *3 *3 *3 -1 *2 o3 -6 o3 o3 -4 *4 *4 *3 -4 -1 o3";
    assert_eq!(expected, sectors.join(" "));

    let gate = map.gates_of(Hex::ZERO).swap_remove(0);
    let expected = Vec2::new(356.37933, -8.069569);
    assert_eq!(expected, gate.position.local_position);
}
