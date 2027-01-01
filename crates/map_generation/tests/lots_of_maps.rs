//! Whatever the random numbers come up with, players need to be able to start there, and everything has to fit.

use bevy::ecs::system::SystemState;
use bevy::math::FloatPow;
use bevy::prelude::{Vec2, World};
use common::components::{Climate, NearbyStar, PlanetSurface, SelectableEntity, Sunlight};
use common::constants::{ASTEROID_BELT_WIDTHS, MINIMUM_DISTANCE_BETWEEN_STATIONS};
use common::simulation_time::SimulationTimestamp;
use common::types::map_layout::MapLayout;
use common::types::map_position::MapPosition;
use common::types::map_settings::{
    BeltFrequency, ClusterSettings, GateFrequency, MapSettings, OreSettings, Percentage,
    SectorShares,
};
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AsteroidData, AsteroidDataId, AsteroidManifest, COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID,
    CRYSTAL_ASTEROID_ID, CRYSTAL_ORE_ITEM_ID, ClusterNames, GameData, HELIUM_ITEM_ID,
    HYDROGEN_ITEM_ID, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemData, ItemId, ItemManifest,
    METHANE_ITEM_ID, PriceRange,
};
use hexx::Hex;
use map_generation::{
    CurrentMap, GateDistance, MapGenerator, MapResources, SectorKind, SectorSummary, StartingMap,
    orbits_in,
};
use persistence::data::{
    AsteroidBeltSaveData, CelestialKindSaveData, IndividualSectorCelestialSaveData, SectorSaveData,
};
use rstest::rstest;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Debug;
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};

const COBALT_ORE_ITEM_ID: ItemId = ItemId::from_name("cobalt_ore_item");
const COBALT_ASTEROID_ID: AsteroidDataId = AsteroidDataId::from_name("cobalt_asteroid");
const ICE_ASTEROID_ID: AsteroidDataId = AsteroidDataId::from_name("ice_asteroid");
const ICE_ITEM_ID: ItemId = ItemId::from_name("ice_item");
const LITHIUM_ITEM_ID: ItemId = ItemId::from_name("lithium_item");
const RARE_EARTHS_ASTEROID_ID: AsteroidDataId = AsteroidDataId::from_name("rare_earths_asteroid");
const RARE_EARTHS_ITEM_ID: ItemId = ItemId::from_name("rare_earths_item");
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

fn with_gate_frequency(percentage: u32) -> MapSettings {
    MapSettings {
        gate_frequency: GateFrequency(Percentage(percentage)),
        ..Default::default()
    }
}

fn with_ore(ore: ItemId, settings: OreSettings) -> MapSettings {
    MapSettings {
        ores: [(ore, settings)].into(),
        ..Default::default()
    }
}

fn with_clusters(min_size: u32, max_size: u32) -> MapSettings {
    MapSettings {
        clusters: ClusterSettings { min_size, max_size },
        ..Default::default()
    }
}

/// Leaves out the empty space between the clusters.
fn sectors_around(map: &MapGenerator, center: Hex, radius: u32) -> Vec<Hex> {
    let sectors = center.range(radius);
    sectors.filter(|x| map.has_sector(*x)).collect()
}

fn create_sector(map: &MapGenerator, sector: Hex) -> SectorSaveData {
    map.create_sector(sector, SimulationTimestamp::MIN, &mut Default::default())
}

fn create_start(map: &MapGenerator) -> StartingMap {
    map.create_start(Some(PersistentFactionId::next()), &mut Default::default())
}

fn kind_of(sector: &SectorSaveData) -> SectorKind {
    match (&sector.features.asteroids, &sector.features.celestials) {
        (None, None) => SectorKind::Empty,
        (Some(_), None) => SectorKind::AsteroidField,
        (None, Some(_)) => SectorKind::StarSystem,
        (Some(_), Some(_)) => panic!("There shouldn't be asteroids in between the planets"),
    }
}

fn belt_in(sector: &SectorSaveData) -> Option<&AsteroidBeltSaveData> {
    let celestials = sector.features.celestials.as_ref();
    celestials.and_then(|x| x.asteroid_belt.as_ref())
}

fn resources_in(sector: &SectorSaveData) -> BTreeSet<ItemId> {
    let features = &sector.features;
    let ores_in_field = (features.asteroids.iter()).flat_map(|x| &x.live_asteroids);
    let gases = (features.celestials.iter())
        .flat_map(|x| &x.celestials)
        .filter_map(|x| match &x.kind {
            CelestialKindSaveData::GasGiant { resources } => Some(resources),
            _ => None,
        });
    let asteroids_in_belt = belt_in(sector).into_iter().flat_map(|x| &x.asteroids);
    let ores = [
        (NEW_ASTEROID, NEW_ORE),
        (IRON_ASTEROID_ID, IRON_ORE_ITEM_ID),
        (CRYSTAL_ASTEROID_ID, CRYSTAL_ORE_ITEM_ID),
        (COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID),
        (COBALT_ASTEROID_ID, COBALT_ORE_ITEM_ID),
        (ICE_ASTEROID_ID, ICE_ITEM_ID),
        (RARE_EARTHS_ASTEROID_ID, RARE_EARTHS_ITEM_ID),
    ];
    let ores = HashMap::from(ores);
    let ores_in_belt = asteroids_in_belt.map(|x| ores[&x.manifest_id]);
    ores_in_field
        .map(|x| x.ore_item_id)
        .chain(ores_in_belt)
        .chain(gases.flatten().copied())
        .collect()
}

#[test]
fn ores_on_planets_depend_on_the_climate() {
    let mut amounts = HashMap::<Climate, HashMap<ItemId, usize>>::new();
    let mut planets_by_climate = HashMap::<Climate, usize>::new();
    for_every_map(|map, seed| {
        for sector in sectors_around(map, Hex::ZERO, 8) {
            let sector = create_sector(map, sector);
            let Some(system) = &sector.features.celestials else {
                continue;
            };
            for planet in &system.celestials {
                let CelestialKindSaveData::Terrestrial { ores } = &planet.kind else {
                    continue;
                };
                assert!((1..=2).contains(&ores.len()), "{seed}: {ores:?}");
                assert_eq!(ores.len(), HashSet::<&ItemId>::from_iter(ores).len());

                let climate = Climate::new(Some(NearbyStar {
                    mass: system.center_mass,
                    distance: planet.local_position.length(),
                }));
                *planets_by_climate.entry(climate).or_default() += 1;
                for ore in ores {
                    *amounts.entry(climate).or_default().entry(*ore).or_default() += 1;
                }
            }
        }
    });

    for (climate, planets) in planets_by_climate {
        assert!(planets > 100, "{climate:?}: {planets}");
        let share = |ore| amounts[&climate].get(&ore).copied().unwrap_or(0) * 100 / planets;
        let lithium = share(LITHIUM_ITEM_ID);
        match climate {
            Climate::Hot => assert_eq!(100, lithium),
            Climate::Molten => assert!((20..45).contains(&lithium), "{lithium}"),
            Climate::Temperate | Climate::Cold => assert_eq!(0, lithium),
        }
        for ore in [IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, COPPER_ORE_ITEM_ID] {
            assert!(share(ore) > 0, "{climate:?}");
        }
        // Asteroids are the only place for these
        assert_eq!(0, share(COBALT_ORE_ITEM_ID) + share(ICE_ITEM_ID));
    }
}

#[rstest]
#[case::small(2, 2)]
#[case::normal(3, 6)]
#[case::large(8, 8)]
#[case::everything(2, 8)]
fn every_start_has_all_we_need(#[case] min_size: u32, #[case] max_size: u32) {
    for_every_map_with(&with_clusters(min_size, max_size), |map, seed| {
        let start = create_start(map);

        let required = [
            IRON_ORE_ITEM_ID,
            CRYSTAL_ORE_ITEM_ID,
            COPPER_ORE_ITEM_ID,
            HYDROGEN_ITEM_ID,
            METHANE_ITEM_ID,
        ];
        let home = &start.sector;
        assert_eq!(map.home(), home.coordinate);
        assert_eq!(SectorKind::StarSystem, kind_of(home));
        assert!(
            resources_in(home).is_superset(&BTreeSet::from(required)),
            "{seed}"
        );
        let cluster = map.cluster_of(home.coordinate);
        assert!((min_size..=max_size).contains(&(cluster.len() as u32)));
        assert!(cluster.iter().all(|x| map.size_of(*x) <= home.size));
        assert!(cluster.iter().all(|x| map.has_sector(*x)));
        let belt = belt_in(home).unwrap();
        for ore in [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID, COPPER_ASTEROID_ID] {
            let asteroids = belt.asteroids.iter().filter(|x| x.manifest_id == ore);
            assert!(asteroids.count() >= 5, "{seed}");
        }
    });
}

/// Players have to get along with this planet, and nobody is able to leave it out.
#[rstest]
#[case::small(2, 2)]
#[case::normal(3, 6)]
#[case::large(8, 8)]
fn every_start_has_a_planet_with_oceans(#[case] min_size: u32, #[case] max_size: u32) {
    for_every_map_with(&with_clusters(min_size, max_size), |map, seed| {
        let start = create_start(map);
        let home = &start.sector;
        let planets = celestials_in(home).iter();
        let mut planets =
            planets.filter(|x| matches!(x.kind, CelestialKindSaveData::Terrestrial { .. }));
        let planet = planets.next().unwrap();
        assert!(planets.next().is_none());
        assert_eq!(start.home_planet.id, planet.id);
        let position = planet.local_position;
        assert_eq!(start.home_planet.position.local_position, position);
        let CelestialKindSaveData::Terrestrial { ores } = &planet.kind else {
            unreachable!()
        };
        assert_eq!(&[IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID], &ores[..]);

        let star = NearbyStar {
            mass: home.features.celestials.as_ref().unwrap().center_mass,
            distance: position.length(),
        };
        assert_eq!(
            "Oceans",
            PlanetSurface::of_planet(planet.mass, Some(star)).to_string()
        );
        let sunlight = Sunlight::new(star).percent();
        assert!((95..=115).contains(&sunlight), "{seed}: {sunlight}");

        // Exactly on the other side of the star
        let generator = home.generator.local_position;
        assert!(generator.distance(-position) < 0.1, "{seed}");
    });
}

/// How many clusters players have to get to one after another, including this one.
fn steps_to_clusters(map: &MapGenerator, max_steps: u32) -> HashMap<Hex, u32> {
    let mut result = HashMap::new();
    let mut newest = map.cluster_of(map.home());
    for steps in 0..=max_steps {
        result.extend(newest.iter().map(|x| (*x, steps)));
        let next = newest.iter().flat_map(|x| gates_of(*x, map));
        let next: HashSet<_> = next.filter(|x| !result.contains_key(x)).collect();
        newest = next.into_iter().flat_map(|x| map.cluster_of(x)).collect();
    }
    result
}

#[test]
fn gates_get_more_expensive_further_away_from_the_start() {
    let mut found = HashMap::<_, u32>::new();
    for_every_map(|map, seed| {
        // That's more than enough to find all of them
        if seed >= 20 {
            return;
        }
        let steps = steps_to_clusters(map, 8);
        for (from, steps_from) in &steps {
            for to in gates_of(*from, map) {
                let Some(steps_to) = steps.get(&to) else {
                    continue;
                };
                let is_first = [*from, to].contains(&map.home());
                let is_same_cluster = map.cluster_of(*from).contains(&to);
                let expected = match steps_from.max(steps_to) {
                    _ if is_same_cluster && is_first => Some(GateDistance::FirstSector),
                    _ if is_same_cluster => None,
                    1..=2 => Some(GateDistance::Close),
                    3..=6 => Some(GateDistance::Far),
                    _ => Some(GateDistance::VeryFar),
                };
                assert_eq!(expected, map.distance_of_gate(*from, to), "{seed}");
                assert_eq!(expected, map.distance_of_gate(to, *from), "{seed}");
                *found.entry(expected).or_default() += 1;
            }
        }
    });
    assert_eq!(1 + GateDistance::ALL.len(), found.len());
}

/// Nobody gets any further without it, because all the other gates need T2 goods.
#[rstest]
#[case::small(2, 2, 25)]
#[case::normal(3, 6, 25)]
#[case::as_few_gates_as_possible(3, 6, 0)]
fn there_is_always_cobalt_behind_the_first_gates(
    #[case] min_size: u32,
    #[case] max_size: u32,
    #[case] gate_frequency: u32,
) {
    // Even if players would like to have as little of it as possible
    let ore = OreSettings {
        frequency: Percentage(0),
        ..Default::default()
    };
    let settings = MapSettings {
        clusters: ClusterSettings { min_size, max_size },
        gate_frequency: GateFrequency(Percentage(gate_frequency)),
        ..with_ore(COBALT_ORE_ITEM_ID, ore)
    };
    for_every_map_with(&settings, |map, seed| {
        let mut close_sectors = steps_to_clusters(map, 1).into_keys();
        assert!(
            close_sectors.any(|x| has_ore(map, x, COBALT_ORE_ITEM_ID)),
            "{seed}"
        );
    });
}

/// T2 modules need cobalt, workers need ice, and the first cluster doesn't have to contain any of it. How many gates players
/// need to open one after another depends on their luck, but nobody should have to search for it forever.
#[rstest]
#[case::cobalt(COBALT_ORE_ITEM_ID, 0.3..0.7)]
#[case::ice(ICE_ITEM_ID, 0.05..0.35)]
fn there_is_always_some_of_it_within_reach(
    #[case] ore: ItemId,
    #[case] expected_average: Range<f32>,
) {
    let mut gates_to_open = Vec::new();
    for_every_map(|map, seed| {
        let mut known: HashSet<_> = map.cluster_of(map.home()).into_iter().collect();
        let mut newest: Vec<_> = known.iter().copied().collect();
        let mut opened = 0;
        while !newest.iter().any(|x| has_ore(map, *x, ore)) {
            opened += 1;
            assert!(opened <= 4, "{seed}");
            let next = newest.iter().flat_map(|x| gates_of(*x, map));
            let next: Vec<_> = next.flat_map(|x| map.cluster_of(x)).collect();
            newest = next.into_iter().filter(|x| known.insert(*x)).collect();
        }
        gates_to_open.push(opened);
    });
    let average = gates_to_open.iter().sum::<u32>() as f32 / gates_to_open.len() as f32;
    assert!(expected_average.contains(&average), "{average}");
}

/// The gates after that need T3 goods, so everything they are made of has to be somewhere in front of them.
#[rstest]
#[case::small(2, 2, 25)]
#[case::normal(3, 6, 25)]
#[case::as_few_gates_as_possible(3, 6, 0)]
#[case::small_with_few_gates(2, 2, 0)]
fn there_is_everything_for_t3_before_the_most_expensive_gates(
    #[case] min_size: u32,
    #[case] max_size: u32,
    #[case] gate_frequency: u32,
) {
    let settings = MapSettings {
        gate_frequency: GateFrequency(Percentage(gate_frequency)),
        ..with_clusters(min_size, max_size)
    };
    for_every_map_with(&settings, |map, seed| {
        let mut missing = vec![RARE_EARTHS_ITEM_ID, LITHIUM_ITEM_ID, HELIUM_ITEM_ID];
        let mut known: HashSet<_> = map.cluster_of(map.home()).into_iter().collect();
        let mut newest: Vec<_> = known.iter().copied().collect();
        for _ in 0..=GateDistance::MAX_FAR {
            for sector in &newest {
                let sector = create_sector(map, *sector);
                let mut found = resources_in(&sector);
                for planet in celestials_in(&sector) {
                    if let CelestialKindSaveData::Terrestrial { ores } = &planet.kind {
                        found.extend(ores);
                    }
                }
                missing.retain(|x| !found.contains(x));
            }
            if missing.is_empty() {
                return;
            }
            let next = newest.iter().flat_map(|x| gates_of(*x, map));
            let next: Vec<_> = next.flat_map(|x| map.cluster_of(x)).collect();
            newest = next.into_iter().filter(|x| known.insert(*x)).collect();
        }
        panic!("{seed}: {missing:?}");
    });
}

fn has_ore(map: &MapGenerator, sector: Hex, ore: ItemId) -> bool {
    resources_in(&create_sector(map, sector)).contains(&ore)
}

#[rstest]
#[case::small(2, 2)]
#[case::normal(3, 6)]
#[case::large(8, 8)]
fn the_first_cluster_has_the_right_size(#[case] min_size: u32, #[case] max_size: u32) {
    let mut sizes = HashSet::new();
    for_every_map_with(&with_clusters(min_size, max_size), |map, _| {
        sizes.insert(map.cluster_of(map.home()).len() as u32);
    });
    assert_eq!(HashSet::from_iter(min_size..=max_size), sizes);
}

/// Nobody sees more than the first sector until they've opened one of its gates.
#[rstest]
#[case::small(2, 2)]
#[case::normal(3, 6)]
#[case::large(8, 8)]
fn everything_around_the_start_is_hidden(#[case] min_size: u32, #[case] max_size: u32) {
    for_every_map_with(&with_clusters(min_size, max_size), |map, seed| {
        let start = create_start(map);
        let home = map.home();
        assert_eq!(home, start.sector.coordinate);
        assert_eq!(map.gates_of(home).len(), start.unexplored_gates.len());

        let mut reachable = HashSet::from([home]);
        for unexplored in &start.unexplored_gates {
            assert!(unexplored.gate.closed.is_some());
            assert_eq!(home, unexplored.gate.position.sector);
            let sectors = map.sectors_behind(unexplored.leads_to);
            assert!(!sectors.contains(&home), "{seed}");
            reachable.extend(sectors);
        }
        let cluster = map.cluster_of(home);
        assert!(cluster.iter().all(|x| reachable.contains(x)), "{seed}");
    });
}

#[test]
fn other_clusters_are_revealed_at_once() {
    for_every_map(|map, seed| {
        let first_cluster = map.cluster_of(map.home());
        let mut sectors = sectors_around(map, Hex::ZERO, 8);
        sectors.retain(|x| !first_cluster.contains(x));
        for sector in sectors {
            let actual: HashSet<_> = map.sectors_behind(sector).into_iter().collect();
            let expected = HashSet::from_iter(map.cluster_of(sector));
            assert_eq!(expected, actual, "{seed} {sector:?}");
        }
    });
}

/// Everything in there would be shown twice, or not at all.
#[test]
fn finds_all_sectors_around_the_start() {
    let layout = MapLayout::default();
    for_every_map(|map, seed| {
        let actual: HashSet<_> = map.sectors_within(6000.0).collect();
        for sector in sectors_around(map, Hex::ZERO, 12) {
            let position = layout.to_global_position(map.position_of(sector));
            if position.length() <= 6000.0 {
                assert!(actual.contains(&sector), "{seed} {sector:?}");
            }
        }
    });
}

/// None of them cover the same space, no matter how large they are.
#[test]
fn sectors_never_overlap() {
    for_every_map(|map, seed| {
        let sectors: Vec<_> = map.sectors_within(8000.0).collect();
        for (i, sector) in sectors.iter().enumerate() {
            for other in &sectors[..i] {
                let [size, other_size] = [sector, other].map(|x| map.size_of(*x).percentage());
                let distance = map
                    .position_of(*sector)
                    .distance_to(map.position_of(*other));
                let min_distance = (size + other_size) as i32;
                assert!(distance >= min_distance, "{seed} {sector:?} {other:?}");
            }
        }
    });
}

/// Gates, planets, stations and the generator either stay where they are, or all of them move along their orbits.
#[rstest]
#[case::as_few_gates_as_possible(0)]
#[case::normal(25)]
#[case::as_many_gates_as_possible(100)]
fn everything_fits_into_its_sector(
    #[case] gate_frequency: u32,
    #[values(0, 100)] star_systems: u32,
) {
    let settings = MapSettings {
        sectors: with_shares(100 - star_systems, star_systems, 0).sectors,
        ..with_gate_frequency(gate_frequency)
    };
    for_every_map_with(&settings, |map, seed| {
        for coordinate in sectors_around(map, Hex::ZERO, 5) {
            let sector = create_sector(map, coordinate);
            assert_eq!(map.size_of(coordinate), sector.size);
            let radius = sector.size.incircle_radius();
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
                if let Some(belt) = belt_in(&sector).filter(|_| distance > 0.0) {
                    // That's the same distance as to everything else, so belts never block another orbit
                    let borders = belt.area.borders();
                    let closest = borders.map(|x| (x - distance).abs());
                    assert!(closest[0].min(closest[1]) >= MINIMUM_DISTANCE_BETWEEN_STATIONS);
                    assert!(!belt.area.is_too_close_to(*position));
                }
                assert!(distance + MINIMUM_DISTANCE_BETWEEN_STATIONS <= radius);
                if is_moving {
                    let mut orbits = [0.0].iter().chain(orbits_in(sector.size));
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
    map.connected_sectors(sector)
}

#[rstest]
#[case::small(2, 2)]
#[case::normal(3, 6)]
#[case::large(8, 8)]
fn both_sides_agree_on_gates(#[case] min_size: u32, #[case] max_size: u32) {
    for_every_map_with(&with_clusters(min_size, max_size), |map, seed| {
        for sector in sectors_around(map, Hex::ZERO, 8) {
            let gates = gates_of(sector, map);
            assert!(!gates.is_empty());
            for other_side in gates {
                assert!(
                    gates_of(other_side, map).contains(&sector),
                    "{seed} {sector:?}"
                );
            }
        }
    });
}

/// Usually, gates within a cluster are always open, so nobody should have to leave it to get to all of its sectors.
#[rstest]
#[case::as_few_gates_as_possible(0)]
#[case::normal(25)]
fn clusters_are_connected_on_their_own(#[case] gate_frequency: u32) {
    for_every_map_with(&with_gate_frequency(gate_frequency), |map, seed| {
        for sector in sectors_around(map, Hex::ZERO, 8) {
            let cluster = map.cluster_of(sector);
            assert!(cluster.contains(&sector));
            let mut reachable = HashSet::from([sector]);
            for _ in &cluster {
                for from in &cluster {
                    if reachable.contains(from) {
                        let gates = gates_of(*from, map).into_iter();
                        reachable.extend(gates.filter(|x| cluster.contains(x)));
                    }
                }
            }
            assert_eq!(cluster.len(), reachable.len(), "{seed} {sector:?}");
            for other in &cluster {
                assert_eq!(cluster, map.cluster_of(*other));
            }
        }
    });
}

/// Finds everything that's reachable from the start without going too far away from it.
fn reachable_sectors(map: &MapGenerator, radius: u32) -> HashSet<Hex> {
    let mut found = HashSet::from([Hex::ZERO]);
    let mut open = VecDeque::from([Hex::ZERO]);
    while let Some(sector) = open.pop_front() {
        for next in gates_of(sector, map) {
            if next.ulength() <= radius && found.insert(next) {
                open.push_back(next);
            }
        }
    }
    found
}

#[rstest]
#[case::only_branches(0, 3, 6)]
#[case::normal(25, 3, 6)]
#[case::everything_is_connected(100, 3, 6)]
#[case::small(0, 2, 2)]
#[case::large(0, 8, 8)]
fn there_is_a_way_to_every_sector(
    #[case] gate_frequency: u32,
    #[case] min_size: u32,
    #[case] max_size: u32,
) {
    let settings = MapSettings {
        clusters: with_clusters(min_size, max_size).clusters,
        ..with_gate_frequency(gate_frequency)
    };
    let mut is_far_enough = 0;
    for_every_map_with(&settings, |map, seed| {
        // It might be necessary to take a detour
        let reachable = reachable_sectors(map, 24);
        for sector in sectors_around(map, Hex::ZERO, 10) {
            assert!(reachable.contains(&sector), "{seed} {sector:?}");
            is_far_enough += 1;
        }
    });
    assert!(is_far_enough > 1000);
}

/// How many sectors have which amount of gates, going up to 1.0. They are far away from the start.
fn shares_of_gates(settings: &MapSettings) -> Vec<f32> {
    let mut sectors_with_gates = vec![0; 10];
    for_every_map_with(settings, |map, _| {
        for sector in sectors_around(map, Hex::new(50, -20), 6) {
            sectors_with_gates[gates_of(sector, map).len()] += 1;
        }
    });
    let total: i32 = sectors_with_gates.iter().sum();
    let shares = sectors_with_gates.into_iter();
    shares.map(|x| x as f32 / total as f32).collect()
}

fn average(shares: &[f32]) -> f32 {
    let shares = shares.iter().enumerate();
    shares.map(|(gates, share)| gates as f32 * share).sum()
}

/// There need to be choke points, dead ends, and sectors with lots of ways to choose from.
#[test]
fn amount_of_gates_varies() {
    let shares = shares_of_gates(&MapSettings::default());
    assert_eq!(0.0, shares[0]);
    assert!((0.1..0.3).contains(&shares[1]), "{shares:?}");
    assert!((0.3..0.5).contains(&shares[2]), "{shares:?}");
    assert!((0.2..0.4).contains(&shares[3]), "{shares:?}");
    assert!((0.05..0.2).contains(&shares[4]), "{shares:?}");
}

#[rstest]
#[case::only_branches(0, 2.0)]
#[case::a_few(10, 2.2)]
#[case::normal(25, 2.45)]
#[case::half_of_them(50, 2.85)]
#[case::everything_is_connected(100, 3.9)]
fn gate_frequency_adds_more_gates(#[case] percentage: u32, #[case] expected: f32) {
    let settings = with_gate_frequency(percentage);
    let actual = average(&shares_of_gates(&settings));
    assert!((actual - expected).abs() < 0.15, "{actual}");

    // That's what players are told before they start the game
    let mut promised = 0.0;
    for_every_map_with(&settings, |map, _| {
        promised += map.average_gates_per_sector() / 200.0
    });
    assert!((actual - promised).abs() < 0.1, "{actual} {promised}");
}

/// Players shouldn't have gates into every direction right away, unless that's also the case everywhere else.
#[test]
fn the_start_is_not_a_hub() {
    let mut gates = Vec::new();
    let mut other_gates = 0.0;
    for_every_map(|map, _| {
        gates.push(gates_of(Hex::ZERO, map).len());
        other_gates += map.average_gates_per_sector() / 200.0;
    });
    let average = gates.iter().sum::<usize>() as f32 / gates.len() as f32;
    assert!((average - other_gates).abs() < 0.4, "{average}");
    for amount in 1..=4 {
        assert!(gates.contains(&amount));
    }
}

/// Without any additional gates, going around in a circle has to be impossible.
#[test]
fn maps_with_nothing_but_branches_do_not_have_any_loops() {
    for_every_map_with(&with_gate_frequency(0), |map, seed| {
        let sectors = reachable_sectors(map, 12);
        let gates: usize = (sectors.iter())
            .map(|x| gates_of(*x, map))
            .map(|x| x.iter().filter(|x| sectors.contains(x)).count())
            .sum();
        assert_eq!(sectors.len() - 1, gates / 2, "{seed}");
    });
}

/// Everything players are able to find in there, except for where exactly it is.
fn contents_of(map: &MapGenerator, sector: Hex) -> impl PartialEq + Debug + use<> {
    let start = map.cluster_of(map.home());
    let features = create_sector(map, sector).features;
    let celestials = features.celestials.into_iter().flat_map(|x| x.celestials);
    (
        start.iter().position(|x| *x == sector),
        map.summary_of(sector),
        features.asteroids,
        celestials.map(|x| (x.kind, x.mass)).collect::<Vec<_>>(),
    )
}

/// It should only add some more gates.
#[test]
fn gate_frequency_does_not_change_what_is_inside() {
    let settings = [0, 25, 50, 100].map(with_gate_frequency);
    let mut world = create_world(0);
    let mut state = SystemState::<MapResources>::new(&mut world);
    let resources = state.get(&world).unwrap();
    for seed in 0..50 {
        let maps =
            [0, 1, 2, 3].map(|i| resources.generator(UniverseSeed::from_seed(seed), &settings[i]));
        for sector in sectors_around(&maps[0], Hex::ZERO, 8) {
            for maps in maps.windows(2) {
                let [contents, other_contents] = [0, 1].map(|i| contents_of(&maps[i], sector));
                assert_eq!(contents, other_contents, "{seed} {sector:?}");
                let [gates, more_gates] = [0, 1].map(|i| gates_of(sector, &maps[i]));
                assert!(gates.iter().all(|x| more_gates.contains(x)));
            }
        }
    }
}

/// Large sectors are something special, everything else is close to what's normal.
#[test]
fn sizes_of_sectors_vary() {
    let mut sizes = Vec::new();
    for_every_map(|map, _| {
        let sectors = sectors_around(map, Hex::new(50, -20), 8).into_iter();
        sizes.extend(sectors.map(|x| map.size_of(x).percentage()));
    });
    let average = sizes.iter().sum::<u32>() as f32 / sizes.len() as f32;
    assert!((95.0..115.0).contains(&average), "{average}");
    assert_eq!(Some(&75), sizes.iter().min());
    assert_eq!(Some(&200), sizes.iter().max());

    let share = |range: RangeInclusive<u32>| {
        let matching = sizes.iter().filter(|x| range.contains(x)).count();
        matching as f32 / sizes.len() as f32
    };
    assert!((0.1..0.25).contains(&share(75..=99)));
    assert!((0.4..0.55).contains(&share(100..=100)));
    assert!((0.02..0.06).contains(&share(166..=200)));
}

/// Otherwise, there wouldn't be a reason to look for large sectors.
#[test]
fn there_is_more_in_larger_sectors() {
    let mut asteroids: HashMap<_, Vec<f32>> = HashMap::new();
    let mut planets: HashMap<_, Vec<f32>> = HashMap::new();
    // Otherwise, there wouldn't be any stars in the smallest ones
    for_every_map_with(&with_shares(45, 40, 15), |map, _| {
        for coordinate in sectors_around(map, Hex::new(50, -20), 8) {
            let size = map.size_of(coordinate);
            let summary = map.summary_of(coordinate);
            let amount: u32 = summary.asteroids.iter().map(|(_, amount)| amount).sum();
            match summary.kind {
                SectorKind::Empty => {}
                SectorKind::AsteroidField => {
                    let density = amount as f32 / size.scale().squared();
                    asteroids.entry(size).or_default().push(density);
                }
                SectorKind::StarSystem => {
                    let sector = create_sector(map, coordinate);
                    let celestials = sector.features.celestials.unwrap().celestials;
                    let amount = celestials.len() as f32 - 1.0;
                    let orbits = orbits_in(size).len();
                    planets.entry(orbits).or_default().push(amount);
                }
            }
        }
    });

    let average = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
    let (small, large): (Vec<_>, Vec<_>) = asteroids
        .into_iter()
        .filter(|(size, _)| *size != SectorSize::NORMAL)
        .partition(|(size, _)| *size < SectorSize::NORMAL);
    for densities in [small, large] {
        let densities: Vec<_> = densities.into_iter().flat_map(|(_, x)| x).collect();
        let density = average(&densities);
        assert!((230.0..270.0).contains(&density), "{density}");
    }

    let average_planets: Vec<_> = (2..=7).map(|x| average(&planets[&x])).collect();
    assert!(average_planets.is_sorted(), "{average_planets:?}");
    assert!((1.8..2.2).contains(&average_planets[1]));
    // Some of them have an asteroid belt instead of a couple of planets
    assert!(
        (4.7..6.0).contains(&average_planets[5]),
        "{average_planets:?}"
    );
}

/// These settings might come from someone else, so nobody knows what's in there.
#[rstest]
#[case::nothing(0, 0)]
#[case::way_too_much(u32::MAX, u32::MAX)]
#[case::minimum_above_maximum(4, 3)]
fn weird_clusters_are_limited(#[case] min_size: u32, #[case] max_size: u32) {
    let settings = with_clusters(min_size, max_size);
    for_every_map_with(&settings, |map, _| {
        assert!(map.has_sector(Hex::ZERO));
        assert!(map.cluster_of(map.home()).len() >= 2);
    });
}

#[test]
fn players_decide_what_a_gate_costs() {
    for (percentage, factor) in [(100, 1), (200, 2), (1000, 10)] {
        let settings = MapSettings {
            gate_cost: Percentage(percentage),
            ..Default::default()
        };
        for distance in GateDistance::ALL {
            let goods = distance.goods(&MapSettings::default()).into_iter();
            let expected: Vec<_> = goods.map(|(item, x)| (item, x * factor)).collect();
            assert_eq!(expected, distance.goods(&settings));
        }

        for_every_map_with(&settings, |map, _| {
            let start = create_start(map);
            for gate in start.unexplored_gates {
                let is_same_cluster = map.cluster_of(map.home()).contains(&gate.leads_to);
                let distance = if is_same_cluster {
                    GateDistance::FirstSector
                } else {
                    GateDistance::Close
                };
                let required_goods = gate.gate.closed.unwrap().required_goods;
                assert_eq!(distance.goods(&settings), required_goods);
            }
        });
    }
}

/// Everything around the start, but neither the start itself nor the sectors that always have a star. Also leaves out the
/// clusters right next to the start, because one of them always has cobalt.
fn summaries(settings: &MapSettings) -> Vec<SectorSummary> {
    let mut result = Vec::new();
    for_every_map_with(settings, |map, _| {
        let start = steps_to_clusters(map, 1);
        let mut sectors = sectors_around(map, Hex::ZERO, 10);
        sectors.retain(|x| !start.contains_key(x) && !is_largest(map, *x));
        result.extend(sectors.into_iter().map(|x| map.summary_of(x)));
    });
    result
}

/// Every cluster has a star in there, even if that's the only one. If there's more than one star with the same size, it
/// doesn't matter which one we choose.
fn is_largest(map: &MapGenerator, sector: Hex) -> bool {
    let sectors = map.cluster_of(sector).into_iter();
    let stars = sectors.filter(|x| map.kind_of(*x) == SectorKind::StarSystem);
    stars.max_by_key(|x| map.size_of(*x)) == Some(sector)
}

#[rstest]
fn every_cluster_has_a_star_in_its_largest_sector(#[values(0, 10)] star_systems: u32) {
    let settings = with_shares(60, star_systems, 40 - star_systems);
    let (mut others, mut extra_stars) = (0, 0);
    for_every_map_with(&settings, |map, seed| {
        let mut clusters = HashSet::new();
        let close_sectors = steps_to_clusters(map, 1);
        for sector in sectors_around(map, Hex::ZERO, 8) {
            let cluster = map.cluster_of(sector);
            if !clusters.insert(cluster[0]) {
                continue;
            }
            let largest = cluster.iter().map(|x| map.size_of(*x)).max().unwrap();
            let kinds = cluster.iter().map(|x| (map.kind_of(*x), map.size_of(*x)));
            let stars = kinds.filter(|(kind, _)| *kind == SectorKind::StarSystem);
            let stars: Vec<_> = stars.collect();
            assert!(stars.iter().any(|(_, size)| *size == largest), "{seed}");
            // Some of the others in there always are something else
            // One of the clusters next to the start always has a field with cobalt
            if !close_sectors.contains_key(&cluster[0]) {
                others += cluster.len() - 1;
                extra_stars += stars.len() - 1;
            }
        }
    });
    let share = extra_stars as f32 * 100.0 / others as f32;
    assert!((share - star_systems as f32).abs() < 1.0, "{share}");
}

/// Gates and generators don't have an orbit of their own.
#[test]
fn everything_can_be_on_every_orbit() {
    let mut gates = [0_usize; 7];
    let mut generators = [0_usize; 7];
    let mut possible = [0_usize; 7];
    for_every_map(|map, _| {
        for coordinate in sectors_around(map, Hex::ZERO, 14) {
            if map.kind_of(coordinate) != SectorKind::StarSystem {
                continue;
            }
            let orbits = orbits_in(map.size_of(coordinate));
            let orbit_of = |position: Vec2| {
                let orbit = orbits
                    .iter()
                    .position(|x| (x - position.length()).abs() < 1.0);
                orbit.unwrap()
            };
            for gate in map.gates_of(coordinate) {
                gates[orbit_of(gate.position.local_position)] += 1;
                (0..orbits.len()).for_each(|x| possible[x] += 1);
            }
            let generator = create_sector(map, coordinate).generator.local_position;
            generators[orbit_of(generator)] += 1;
        }
    });
    for i in 0..7 {
        // There are fewer places that are close to the star
        assert!(gates[i] * 20 > possible[i], "{gates:?} {possible:?}");
        assert!(generators[i] > 5, "{generators:?}");
    }
}

/// A field or a belt with a single kind of asteroids would look boring.
#[test]
fn asteroids_are_always_mixed() {
    let mut kinds = HashMap::<usize, usize>::new();
    let mut shares = Vec::new();
    for_every_map(|map, seed| {
        for sector in sectors_around(map, Hex::ZERO, 8) {
            let asteroids = map.summary_of(sector).asteroids;
            let Some((_, most)) = asteroids.first() else {
                continue;
            };
            let different: HashSet<_> = asteroids.iter().map(|(id, _)| id).collect();
            assert!(
                different.len() >= 2 && different.len() == asteroids.len(),
                "{seed}"
            );
            assert!(asteroids.iter().all(|(_, x)| x <= most && *x > 0));
            *kinds.entry(asteroids.len()).or_default() += 1;
            let total: u32 = asteroids.iter().map(|(_, amount)| amount).sum();
            shares.push(most * 100 / total);
        }
    });
    assert!(kinds[&2] > kinds[&3] && kinds[&3] > kinds[&4], "{kinds:?}");
    // Sometimes it's almost the same amount of everything, sometimes there's a lot more of the first one
    assert!(shares.iter().min().unwrap() < &35);
    assert!(shares.iter().max().unwrap() > &75);
}

fn with_shares(asteroid_fields: u32, star_systems: u32, empty: u32) -> MapSettings {
    MapSettings {
        sectors: SectorShares {
            asteroid_fields,
            star_systems,
            empty,
        },
        ..Default::default()
    }
}

/// How common it is, going up to 1.0.
fn share_of<'a>(kind: SectorKind, sectors: impl IntoIterator<Item = &'a SectorSummary>) -> f32 {
    let (mut matching, mut total) = (0, 0);
    for sector in sectors {
        matching += usize::from(sector.kind == kind);
        total += 1;
    }
    matching as f32 / total as f32
}

#[rstest]
#[case::only_asteroids([1, 0, 0], SectorKind::AsteroidField)]
#[case::only_stars([0, 1, 0], SectorKind::StarSystem)]
#[case::nothing([0, 0, 0], SectorKind::Empty)]
fn there_does_not_have_to_be_everything(#[case] shares: [u32; 3], #[case] kind: SectorKind) {
    let [asteroid_fields, star_systems, empty] = shares;
    let settings = with_shares(asteroid_fields, star_systems, empty);
    assert_eq!(1.0, share_of(kind, &summaries(&settings)));
}

/// The size of a sector makes a difference for what's in there, and the settings for clusters make a difference for how
/// many large ones there are. But on the entire map, there still has to be as much of everything as players have asked for.
#[rstest]
#[case::normal(with_shares(60, 0, 40))]
#[case::some_more_stars(with_shares(55, 10, 35))]
#[case::lots_of_stars(with_shares(10, 80, 10))]
#[case::lots_of_empty_space(with_shares(30, 25, 45))]
#[case::does_not_add_up(with_shares(200, 100, 100))]
#[case::way_too_much(with_shares(u32::MAX, u32::MAX, u32::MAX))]
fn players_decide_which_sectors_there_are(
    #[case] settings: MapSettings,
    #[values((2, 3), (3, 6))] cluster_size: (u32, u32),
) {
    let settings = MapSettings {
        clusters: with_clusters(cluster_size.0, cluster_size.1).clusters,
        ..settings
    };
    let sectors = summaries(&settings);
    let shares = settings.sectors;
    let expected = [
        (SectorKind::AsteroidField, shares.asteroid_fields),
        (SectorKind::StarSystem, shares.star_systems),
        (SectorKind::Empty, shares.empty),
    ];
    let total: f32 = expected.iter().map(|(_, share)| *share as f32).sum();
    for (kind, expected) in expected {
        let expected = expected as f32 / total;
        let actual = share_of(kind, &sectors);
        assert!((expected - actual).abs() < 0.03, "{kind:?} {actual}");
    }
}

/// There's more space for planets in large sectors, and small ones still have more than enough of it for asteroids.
#[test]
fn larger_sectors_have_more_stars_and_less_asteroids() {
    let sectors = summaries(&with_shares(45, 40, 15));
    let shares = |sizes: RangeInclusive<u32>| {
        let is_matching = |x: &&SectorSummary| sizes.contains(&x.size.percentage());
        [
            SectorKind::AsteroidField,
            SectorKind::StarSystem,
            SectorKind::Empty,
        ]
        .map(|kind| share_of(kind, sectors.iter().filter(is_matching)))
    };
    let sizes = [75..=95, 100..=100, 105..=130, 131..=200].map(shares);
    assert!(
        sizes.is_sorted_by(|[asteroids, stars, _], [next_asteroids, next_stars, _]| {
            asteroids > next_asteroids && stars < next_stars
        })
    );

    // It's still possible to find everything everywhere
    let [
        [small_field, small_system, _],
        ..,
        [large_field, large_system, _],
    ] = sizes;
    assert!((0.6..0.8).contains(&small_field), "{small_field}");
    assert!((0.1..0.25).contains(&small_system), "{small_system}");
    assert!((0.1..0.3).contains(&large_field), "{large_field}");
    assert!((0.6..0.8).contains(&large_system), "{large_system}");
    // They're just empty space, no matter how much of it there is
    for [_, _, empty] in sizes {
        assert!((0.1..0.2).contains(&empty), "{empty}");
    }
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
            fields.partition(|x| x.asteroids.first().unwrap().0 == IRON_ASTEROID_ID);
        iron.len() as f32 / other.len() as f32
    };
    // Compared to crystals, copper and ice, which are just as common as usual, and to cobalt with half of that
    assert_eq!(0.0, fields_with(0));
    assert!((0.055..0.09).contains(&fields_with(25)));
    assert!((0.25..0.32).contains(&fields_with(100)));
    assert!((1.0..1.3).contains(&fields_with(400)));
}

/// All other ores stay the same, and so does everything else about the map.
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
        for sector in sectors_around(&normal, Hex::ZERO, 7) {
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
        for coordinate in sectors_around(map, Hex::ZERO, 5) {
            let sector = create_sector(map, coordinate);
            let summary = map.summary_of(coordinate);
            assert_eq!(kind_of(&sector), summary.kind);
            let celestials = sector.features.celestials.iter();
            let mut celestials = celestials.flat_map(|x| &x.celestials);
            let star = celestials.find(|x| x.kind == CelestialKindSaveData::Star);
            assert_eq!(star.map(|x| SpectralClass::new(x.mass)), summary.star);

            let ores = summary
                .asteroids
                .iter()
                .map(|(id, _)| asteroids[id].material);
            let resources: BTreeSet<_> = ores.chain(summary.gases).collect();
            assert_eq!(resources_in(&sector), resources);
            let expected: u32 = summary.asteroids.iter().map(|(_, amount)| amount).sum();
            let in_belt = belt_in(&sector).map_or(0, |x| x.asteroids.len());
            let in_field = sector.features.asteroids;
            let in_field = in_field.map_or(0, |x| x.live_asteroids.len());
            assert_eq!(expected as usize, in_field + in_belt);
        }
    });
}

/// It's always the case where players start, so that one doesn't count.
#[test]
fn some_stars_have_an_asteroid_belt() {
    let mut belts = 0;
    let mut large_systems = 0;
    let mut widths = Vec::new();
    let mut amounts = Vec::new();
    for_every_map(|map, seed| {
        for coordinate in sectors_around(map, Hex::ZERO, 7) {
            let sector = create_sector(map, coordinate);
            let is_start = coordinate == map.home();
            let orbits = orbits_in(sector.size);
            let is_large = kind_of(&sector) == SectorKind::StarSystem && orbits.len() > 2;
            large_systems += usize::from(is_large && !is_start);
            let Some(belt) = belt_in(&sector) else {
                continue;
            };
            belts += usize::from(!is_start);
            assert!(is_large, "{seed}");
            let [inner_border, outer_border] = belt.area.borders();
            assert!(orbits[0] < inner_border && outer_border < orbits[orbits.len() - 1]);

            assert!(ASTEROID_BELT_WIDTHS.contains(&belt.area.width));
            widths.push(belt.area.width);
            amounts.push((belt.area.width, belt.asteroids.len() as f32));

            // It's a full ring, and all of the asteroids stay inside
            let positions = || belt.asteroids.iter().map(|x| x.local_position);
            let mut angles: Vec<_> = positions().map(|x| x.to_angle()).collect();
            angles.sort_by(f32::total_cmp);
            angles.push(angles[0] + std::f32::consts::TAU);
            let gaps = angles
                .windows(2)
                .map(|x| (x[1] - x[0]) * belt.area.orbit_radius);
            assert!(gaps.fold(0.0, f32::max) < 45.0);
            let max_offset = belt.area.width / 2.0 - SelectableEntity::ASTEROID_RADIUS;
            assert!(
                positions()
                    .all(|x| (x.length() - belt.area.orbit_radius).abs() < max_offset + 0.01)
            );
        }
    });
    let share = belts as f32 / large_systems as f32;
    assert!((0.28..0.39).contains(&share), "{share}");

    // Wide belts aren't just more spread out
    let average_asteroids = |range: RangeInclusive<f32>| {
        let belts = amounts.iter().filter(|(width, _)| range.contains(width));
        belts.clone().map(|(_, amount)| amount).sum::<f32>() / belts.count() as f32
    };
    assert!(average_asteroids(140.0..=200.0) > 3.0 * average_asteroids(0.0..=80.0));

    // There are narrow and wide ones, and also something in between
    let narrow = widths.iter().filter(|x| **x < 80.0).count();
    let wide = widths.iter().filter(|x| **x > 140.0).count();
    let in_between = widths.len() - narrow - wide;
    for amount in [narrow, in_between, wide] {
        assert!(amount * 10 > widths.len(), "{narrow}, {in_between}, {wide}");
    }
}

/// The higher the frequency, the more belts there are. It doesn't change the ones that are already there.
#[test]
fn belt_frequency_only_adds_more_belts() {
    let settings = [0, 33, 70, 100].map(|x| MapSettings {
        belt_frequency: BeltFrequency(Percentage(x)),
        ..Default::default()
    });
    let mut world = create_world(0);
    let mut state = SystemState::<MapResources>::new(&mut world);
    let resources = state.get(&world).unwrap();
    let mut belts = [0; 4];
    let mut large_systems = 0;
    for seed in 0..50 {
        let seed = UniverseSeed::from_seed(seed);
        let maps = settings.each_ref().map(|x| resources.generator(seed, x));
        for coordinate in sectors_around(&maps[0], Hex::ZERO, 8) {
            let sectors = maps.each_ref().map(|x| create_sector(x, coordinate));
            let is_start = coordinate == maps[0].home();
            let is_star_system = kind_of(&sectors[0]) == SectorKind::StarSystem;
            let has_space = is_star_system && orbits_in(sectors[0].size).len() > 2;
            large_systems += usize::from(has_space && !is_start);

            let found = sectors.each_ref().map(belt_in);
            for (amount, belt) in belts.iter_mut().zip(&found) {
                // Players always start next to one
                *amount += usize::from(belt.is_some() && !is_start);
            }
            for belts in found.windows(2) {
                if let Some(belt) = &belts[0] {
                    let same_belt = belts[1].as_ref().unwrap();
                    assert_eq!(belt.area, same_belt.area);
                    assert_eq!(belt.asteroids.len(), same_belt.asteroids.len());
                }
            }
        }
    }
    let shares = belts.map(|x| x as f32 / large_systems as f32);
    assert_eq!([0.0, 1.0], [shares[0], shares[3]]);
    assert!((0.28..0.38).contains(&shares[1]), "{shares:?}");
    assert!((0.65..0.75).contains(&shares[2]), "{shares:?}");
}

#[test]
fn there_is_a_bit_of_everything() {
    let mut kinds: HashMap<_, usize> = HashMap::new();
    let mut resources: HashMap<_, usize> = HashMap::new();
    for_every_map(|map, _| {
        for coordinate in sectors_around(map, Hex::new(20, -10), 5) {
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
    assert!((0.28..0.35).contains(&share(kinds[&SectorKind::Empty])));
    assert!((0.42..0.50).contains(&share(kinds[&SectorKind::AsteroidField])));
    assert!((0.2..0.25).contains(&share(kinds[&SectorKind::StarSystem])));
    let common_ores = [
        IRON_ORE_ITEM_ID,
        CRYSTAL_ORE_ITEM_ID,
        COPPER_ORE_ITEM_ID,
        ICE_ITEM_ID,
    ];
    for ore in common_ores {
        assert!((0.25..0.35).contains(&share(resources[&ore])));
    }
    // It's supposed to be uncommon
    assert!((0.12..0.2).contains(&share(resources[&COBALT_ORE_ITEM_ID])));
    for gas in [HYDROGEN_ITEM_ID, METHANE_ITEM_ID] {
        assert!((0.08..0.15).contains(&share(resources[&gas])));
    }
    assert!((0.04..0.07).contains(&share(resources[&HELIUM_ITEM_ID])));
}

/// There's nothing to change in here if there are more of them in the data files.
#[test]
fn new_resources_can_be_found() {
    let mut world = create_world(42);
    let new_asteroid = AsteroidData {
        name: "New Asteroid".to_string(),
        material: NEW_ORE,
        amount: 0..1,
        frequency: 100,
        sprite: PathBuf::new(),
    };
    world.insert_resource(AsteroidManifest::from_iter([(NEW_ASTEROID, new_asteroid)]));
    let new_gas = ItemData {
        name: "New Gas".to_string(),
        icon: PathBuf::new(),
        color: Default::default(),
        price: PriceRange::new(1, 10),
        size: 1,
        is_gas: true,
        gas_frequency: 100,
        is_ore: false,
    };
    world.insert_resource(ItemManifest::from_iter([(NEW_GAS, new_gas)]));

    let mut state = SystemState::<CurrentMap>::new(&mut world);
    let map = state.get(&world).unwrap();
    let map = map.generator();
    let sectors = sectors_around(&map, Hex::new(20, -10), 7).into_iter();
    let sectors = sectors.map(|x| create_sector(&map, x));
    let resources: BTreeSet<_> = sectors.flat_map(|x| resources_in(&x)).collect();
    assert_eq!(BTreeSet::from([NEW_ORE, NEW_GAS]), resources);
}

/// Ids and timestamps depend on when a sector is created, but nothing else does.
#[test]
fn the_order_does_not_matter() {
    for_every_map(|map, seed| {
        let sector = *sectors_around(map, Hex::new(5, -1), 5).last().unwrap();
        let mut ids = NextPersistentIds::default();
        let create = |ids: &mut _| {
            let mut result = map.create_sector(sector, SimulationTimestamp::MIN, ids);
            let asteroids = result.features.asteroids.iter_mut();
            for asteroid in asteroids.flat_map(|x| &mut x.live_asteroids) {
                asteroid.id = NextPersistentIds::default().asteroid();
            }
            let celestials = result.features.celestials.iter_mut();
            let belts = celestials.filter_map(|x| x.asteroid_belt.as_mut());
            for asteroid in belts.flat_map(|x| &mut x.asteroids) {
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
        if !map.has_sector(sector) {
            return "......".to_string();
        }
        let kind = match map.kind_of(sector) {
            SectorKind::Empty => '-',
            SectorKind::AsteroidField => 'o',
            SectorKind::StarSystem => '*',
        };
        let size = map.size_of(sector).percentage();
        format!("{kind}{}:{size:03}", map.gates_of(sector).len())
    };
    let rows: Vec<_> = (-5..=5)
        .rev()
        .map(|y| {
            let sectors = (-5..=5).map(|x| Hex::new(x - y / 2, y));
            sectors.map(describe).collect::<Vec<_>>().join(" ")
        })
        .collect();
    let expected = [
        "...... ...... ...... ...... ...... ...... -4:100 ...... ...... ...... ......",
        "...... *4:180 ...... ...... ...... ...... ...... ...... *2:130 ...... ......",
        "...... ...... o1:100 ...... ...... ...... ...... ...... ...... ...... ......",
        "...... ...... o3:100 o1:075 ...... ...... ...... ...... ...... ...... ......",
        "...... ...... ...... ...... ...... ...... ...... ...... ...... ...... ......",
        "o3:100 ...... ...... ...... ...... *2:139 ...... ...... ...... ...... ......",
        "...... o2:130 ...... ...... ...... ...... ...... -3:100 ...... ...... ......",
        "...... ...... ...... ...... o1:090 ...... -3:100 ...... ...... -3:100 o2:081",
        "o3:100 ...... ...... ...... ...... ...... ...... ...... ...... ...... o3:105",
        "...... ...... ...... ...... ...... o2:124 ...... ...... ...... ...... ......",
        "...... ...... ...... ...... ...... ...... ...... ...... ...... ...... ......",
    ];
    assert_eq!(expected.as_slice(), rows);

    let start = map.cluster_of(map.home());
    let positions: Vec<_> = start.iter().map(|x| map.position_of(*x)).collect();
    let expected = [(239, -120), (0, 0), (158, -229), (372, -344), (159, 80)];
    assert_eq!(
        expected.map(|(x, y)| MapPosition::new(x, y)).as_slice(),
        positions
    );

    let gate = map.gates_of(Hex::ZERO).swap_remove(0);
    let expected = Vec2::new(203.98955, -478.31815);
    assert_eq!(expected, gate.position.local_position);
}

fn celestials_in(sector: &SectorSaveData) -> &[IndividualSectorCelestialSaveData] {
    let celestials = sector.features.celestials.as_ref();
    celestials.map_or(&[], |x| &x.celestials)
}

/// Clusters may use the same name again once there are none left, but then they also have a number.
#[test]
fn everything_has_its_own_name() {
    let mut world = create_world(42);
    let amount = world.resource::<ClusterNames>().as_slice().len();
    let mut state = SystemState::<CurrentMap>::new(&mut world);
    let map = state.get(&world).unwrap();
    let map = map.generator();

    let sectors: Vec<_> = map.sectors_within(60_000.0).collect();
    let mut names = HashSet::new();
    let mut clusters = HashMap::<String, HashSet<Hex>>::new();
    for sector in sectors {
        let name = map.name_of(sector);
        let (cluster, _) = name.rsplit_once(' ').unwrap();
        let first_sector = map.cluster_of(sector)[0];
        let sectors = clusters.entry(cluster.to_string()).or_default();
        sectors.insert(first_sector);
        assert!(names.insert(name.clone()), "There are two of {name}");
    }
    assert!(clusters.len() > amount, "None of them had to be used again");
    for (name, sectors) in clusters {
        assert_eq!(1, sectors.len(), "There are two clusters called {name}");
    }
}

#[test]
fn sectors_and_planets_are_named_after_their_cluster() {
    for_every_map(|map, seed| {
        let start = create_start(map);
        let cluster = map.cluster_of(Hex::ZERO);
        let first_name = map.name_of(cluster[0]);
        let cluster_name = first_name.strip_suffix(" A").unwrap();
        for (sector, letter) in cluster.iter().zip('A'..) {
            assert_eq!(format!("{cluster_name} {letter}"), map.name_of(*sector));
        }

        let sectors = cluster.iter().map(|x| create_sector(map, *x));
        for sector in &sectors.collect::<Vec<_>>() {
            let name = &sector.name;
            assert_eq!(map.name_of(sector.coordinate), *name, "Seed {seed}");
            let mut celestials: Vec<_> = celestials_in(sector).iter().collect();
            celestials.sort_by(|a, b| {
                let [a, b] = [a, b].map(|x| x.local_position.length());
                a.total_cmp(&b)
            });
            let names: Vec<_> = celestials.iter().map(|x| x.name.clone()).collect();
            let numerals = ["", "-I", "-II", "-III", "-IV", "-V", "-VI", "-VII"];
            let expected = numerals.iter().take(names.len());
            let expected: Vec<_> = expected.map(|x| format!("{name}{x}")).collect();
            assert_eq!(expected, names, "Seed {seed}");
        }
        for gate in &start.unexplored_gates {
            assert_eq!(map.name_of(gate.leads_to), gate.leads_to_name);
        }
    });
}

#[test]
fn other_seeds_lead_to_other_names() {
    let mut names = HashSet::new();
    for_every_map(|map, _| {
        names.insert(map.name_of(Hex::ZERO));
    });
    assert!(names.len() > 100, "There are only {}", names.len());
}
