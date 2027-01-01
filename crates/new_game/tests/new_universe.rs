use bevy::ecs::system::SystemState;
use bevy::prelude::World;
use common::components::{NearbyStar, SelectableEntity, Sunlight};
use common::constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
use common::types::map_layout::MapLayout;
use common::types::map_settings::{ClusterSettings, GateFrequency, MapSettings, Percentage};
use common::types::universe_seed::UniverseSeed;
use game_data::{AsteroidManifest, GameData};
use map_generation::MapResources;
use new_game::{
    MAX_STATION_SIZE, MapPreset, NewGameSettings, StartingBase, StartingShip, StartingStation,
    create_random_universe,
};
use persistence::data::{StationSaveData, UniverseSaveData};
use rstest::rstest;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

fn create_world() -> World {
    let mut world = World::new();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    GameData::load(&data, &mut world).unwrap();
    world.insert_resource(MapLayout::default());
    world
}

/// How many there are of everything, without the numbers at the end of their names.
fn count<'a>(names: impl Iterator<Item = &'a String>) -> BTreeMap<&'a str, u32> {
    let mut result = BTreeMap::new();
    for name in names {
        let name = name.trim_end_matches(|x: char| x.is_ascii_digit() || x == ' ');
        *result.entry(name).or_default() += 1;
    }
    result
}

fn count_ships(universe: &UniverseSaveData) -> BTreeMap<&str, u32> {
    count(universe.ships.iter().map(|x| &x.name))
}

fn count_stations(universe: &UniverseSaveData) -> BTreeMap<&str, u32> {
    count(stations_in_space(universe).map(|x| &x.name))
}

/// Leaves out the colony.
fn stations_in_space(universe: &UniverseSaveData) -> impl Iterator<Item = &StationSaveData> {
    universe.stations.iter().filter(|x| x.colony.is_none())
}

#[test]
fn players_start_with_almost_nothing() {
    let universe = create_random_universe(&mut create_world(), &NewGameSettings::default());

    let ships = [("Builder", 1), ("Iron Miner", 1), ("Trader", 1)];
    assert_eq!(BTreeMap::from(ships), count_ships(&universe));

    let [colony] = &universe.stations[..] else {
        panic!("There shouldn't be anything except for the colony");
    };
    let mut sectors = universe.sectors.iter();
    let home = sectors.find(|x| x.coordinate == colony.position.sector);
    let home = home.unwrap();
    let celestials = &home.features.celestials.as_ref().unwrap().celestials;
    let planet = colony.colony.as_ref().unwrap().planet;
    let planet = celestials.iter().find(|x| x.id == planet).unwrap();
    assert_eq!(planet.name, colony.name);
    assert_eq!(planet.local_position, colony.position.local_position);
    assert!(universe.sectors.iter().all(|x| x.owner.is_none()));
}

#[test]
fn players_choose_what_they_start_with() {
    let base = StartingBase {
        ships: vec![(StartingShip::Trader, 200), (StartingShip::Builder, 0)],
        stations: vec![
            (StartingStation::Forge, 3),
            (StartingStation::SolarFarm, 2),
            (StartingStation::Shipyard, 0),
        ],
    };
    let settings = NewGameSettings {
        base,
        ..Default::default()
    };
    let universe = create_random_universe(&mut create_world(), &settings);
    assert_eq!(BTreeMap::from([("Trader", 200)]), count_ships(&universe));
    let stations = BTreeMap::from([("Forge", 1), ("Solar Farm", 1)]);
    assert_eq!(stations, count_stations(&universe));

    // They have more of everything instead
    for station in stations_in_space(&universe) {
        let (size, modules, goods) = match station.name.as_str() {
            "Forge" => (3, 3, 3 * 250),
            _ => (2, 2 * 4, 2 * 200),
        };
        let production = station.production_modules.as_ref().unwrap();
        assert_eq!(modules, production.modules[0].amount);
        assert_eq!(size, station.storage_modules[0].1);
        assert_eq!(size, station.docking_modules[0].1);
        let items = &station.inventory.as_ref().unwrap().items;
        assert_eq!(goods, items.iter().map(|(_, amount)| amount).sum::<u32>());
    }
}

/// Nobody would be able to use their stations otherwise.
#[test]
fn whoever_starts_with_stations_already_owns_the_first_sector() {
    let base = StartingBase {
        stations: vec![(StartingStation::Forge, 1)],
        ..Default::default()
    };
    let settings = NewGameSettings {
        base,
        ..Default::default()
    };
    let universe = create_random_universe(&mut create_world(), &settings);
    for sector in &universe.sectors {
        let is_home = sector.coordinate == universe.stations[0].position.sector;
        assert_eq!(is_home, sector.owner.is_some());
    }

    // All of them have their own id, and so does everything that's built later on
    let mut ids: HashSet<_> = universe.stations.iter().map(|x| x.id).collect();
    assert_eq!(2, ids.len());
    let mut next_ids = universe.session.next_ids;
    assert!(ids.insert(next_ids.station()));
}

/// The colony is the only thing that's always there.
#[test]
fn it_is_possible_to_start_with_nothing() {
    let settings = NewGameSettings {
        base: StartingBase {
            ships: Vec::new(),
            stations: Vec::new(),
        },
        ..Default::default()
    };
    let universe = create_random_universe(&mut create_world(), &settings);
    assert!(universe.ships.is_empty());
    assert!(stations_in_space(&universe).next().is_none());
}

/// Gates take up most of the space, and the largest sector of a small cluster often isn't that large, so having both is the
/// worst case.
#[rstest]
#[case::normal(25, ClusterSettings::default())]
#[case::as_many_gates_as_possible(100, ClusterSettings::default())]
#[case::worst_case(100, ClusterSettings { min_size: 2, max_size: 2 })]
fn there_is_always_enough_space_for_all_stations(
    #[case] gate_frequency: u32,
    #[case] clusters: ClusterSettings,
) {
    let mut world = create_world();
    let mut settings = NewGameSettings::default();
    settings.map.gate_frequency = GateFrequency(Percentage(gate_frequency));
    settings.map.clusters = clusters;
    // Nobody is going to look at them
    for (_, amount) in &mut settings.base.ships {
        *amount = 0;
    }
    for (_, amount) in &mut settings.base.stations {
        *amount = MAX_STATION_SIZE;
    }

    for seed in 0..100 {
        settings.seed = seed;
        let universe = create_random_universe(&mut world, &settings);
        assert_eq!(
            settings.base.stations.len() + 1,
            universe.stations.len(),
            "{seed}"
        );

        let mut state = SystemState::<MapResources>::new(&mut world);
        let resources = state.get(&world).unwrap();
        let map = resources.generator(UniverseSeed::from_seed(seed), &settings.map);
        let home = map.starting_area().home;
        for (i, station) in universe.stations.iter().enumerate() {
            assert_eq!(home, station.position.sector);
            for other in &universe.stations[..i] {
                let distance = station
                    .position
                    .local_position
                    .distance(other.position.local_position);
                let radius = SelectableEntity::Station.radius();
                assert!(distance >= MINIMUM_DISTANCE_BETWEEN_STATIONS + radius);
            }
        }
    }
}

/// Otherwise, it could take forever until the first generators have enough energy cells.
#[test]
fn the_first_solar_farm_always_has_enough_sunlight() {
    let mut world = create_world();
    let mut settings = NewGameSettings::default();
    settings.base.stations = vec![(StartingStation::SolarFarm, 1)];
    for seed in 0..100 {
        settings.seed = seed;
        let universe = create_random_universe(&mut world, &settings);
        let mut stations = universe.stations.iter();
        let farm = stations.find(|x| x.name == "Solar Farm").unwrap();
        let mut sectors = universe.sectors.iter();
        let sector = sectors.find(|x| x.coordinate == farm.position.sector);
        let celestials = sector.and_then(|x| x.features.celestials.as_ref());
        let sunlight = Sunlight::new(NearbyStar {
            mass: celestials.unwrap().center_mass,
            distance: farm.position.local_position.length(),
        });
        assert!(
            (95..=115).contains(&sunlight.percent()),
            "{seed}: {sunlight}"
        );
    }
}

/// The settings are required for as long as somebody is able to open a gate, so they have to be a part of the save file.
#[test]
fn settings_become_a_part_of_the_universe() {
    let map = MapSettings {
        gate_cost: Percentage(300),
        ..Default::default()
    };
    let settings = NewGameSettings {
        seed: 123,
        map: map.clone(),
        ..Default::default()
    };
    let universe = create_random_universe(&mut create_world(), &settings);
    assert_eq!(UniverseSeed::from_seed(123), universe.session.seed);
    assert_eq!(map, universe.session.map_settings);
}

#[test]
fn presets_are_different_from_each_other() {
    let world = create_world();
    let asteroids = world.resource::<AsteroidManifest>();
    let presets = MapPreset::ALL.map(|x| x.settings(asteroids));
    for (i, preset) in presets.iter().enumerate() {
        assert!(!presets[..i].contains(preset));
        // Players see a slider for each of them, so none of them should be missing
        assert_eq!(asteroids.iter().count(), preset.ores.len());
    }
}
