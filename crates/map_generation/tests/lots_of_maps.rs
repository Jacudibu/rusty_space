//! Whatever the random numbers come up with, players need to be able to start there, and everything has to fit.

use bevy::ecs::system::SystemState;
use bevy::prelude::{Vec2, World};
use common::components::SelectableEntity;
use common::constants::{MINIMUM_DISTANCE_BETWEEN_STATIONS, SECTOR_INCIRCLE_RADIUS};
use common::simulation_time::SimulationTimestamp;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AsteroidData, AsteroidDataId, AsteroidManifest, CRYSTAL_ORE_ITEM_ID, GameData,
    HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID, ItemData, ItemId, ItemManifest, PriceRange,
};
use hexx::Hex;
use map_generation::{MapGenerator, ORBITS, SectorKind, StartingMap};
use persistence::data::{CelestialKindSaveData, SectorSaveData};
use std::collections::{BTreeSet, HashMap, HashSet};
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
    world
}

/// Calls the given function for lots of different seeds.
fn for_every_map(mut check: impl FnMut(&MapGenerator, u64)) {
    let mut world = create_world(0);
    let mut state = SystemState::<MapGenerator>::new(&mut world);
    for seed in 0..200 {
        world.insert_resource(UniverseSeed::from_seed(seed));
        check(&state.get(&world).unwrap(), seed);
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

/// Gates, planets and the generator either stay where they are, or all of them move along their orbits.
#[test]
fn everything_fits_into_its_sector() {
    for_every_map(|map, seed| {
        for coordinate in Hex::ZERO.range(3) {
            let sector = create_sector(map, coordinate);
            let gates = map.gates_of(coordinate).into_iter();
            let mut things: Vec<_> = gates
                .map(|x| (x.position.local_position, SelectableEntity::Gate))
                .collect();
            let generator = sector.generator.local_position;
            things.push((generator, SelectableEntity::Generator));
            if let Some(position) = map.free_position_in_star_system(coordinate) {
                things.push((position.local_position, SelectableEntity::Station));
            }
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

    let mut state = SystemState::<MapGenerator>::new(&mut world);
    let map = state.get(&world).unwrap();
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
    let mut state = SystemState::<MapGenerator>::new(&mut world);
    let map = state.get(&world).unwrap();
    let describe = |sector: Hex| {
        let kind = match map.kind_of(sector) {
            SectorKind::Empty => '-',
            SectorKind::AsteroidField => 'o',
            SectorKind::StarSystem => '*',
        };
        format!("{kind}{}", map.gates_of(sector).len())
    };
    let sectors: Vec<_> = Hex::ZERO.range(2).map(describe).collect();
    let expected = "o2 -2 o4 o3 o3 *3 o1 *2 o3 -6 o3 *3 o4 *4 o4 o3 o4 o1 *3";
    assert_eq!(expected, sectors.join(" "));

    let gate = map.gates_of(Hex::ZERO).swap_remove(0);
    let expected = Vec2::new(356.37933, -8.069569);
    assert_eq!(expected, gate.position.local_position);
}
