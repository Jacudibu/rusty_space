//! Runs entire simulations to verify that asteroids never get lost on their way through a sector.

mod helpers;

use bevy::prelude::{App, Entity, Vec2, With};
use common::components::{Asteroid, AsteroidBelt, InSector, Ship};
use common::constants::SECTOR_SIZE;
use common::session_data::ship_configs::MOCK_MINING_SHIP_CONFIG_ID;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use game_data::{
    COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemId,
};
use helpers::*;
use persistence::data::{
    AsteroidBeltSaveData, AsteroidSaveData, AutoMineStateSaveData, CelestialKindSaveData,
    ShipBehaviorSaveData,
};
use rstest::rstest;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::SectorAsteroidBuilder;

fn create_universe(size: SectorSize, position: Vec2, velocity: Vec2) -> App {
    let mut asteroids = SectorAsteroidBuilder::new();
    asteroids.asteroid_materials.push(IRON_ORE_ITEM_ID);
    asteroids.live_asteroids.push(AsteroidSaveData {
        id: PersistentAsteroidId::next(),
        manifest_id: IRON_ASTEROID_ID,
        ore_item_id: IRON_ORE_ITEM_ID,
        ore_current: 100,
        ore_max: 100,
        position,
        rotation: 0.0,
        velocity,
        angular_velocity: 0.0,
        lifetime: SimulationTimestamp::from(200),
        origin: None,
    });

    let mut universe = create_test_app();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_size(size)
        .with_asteroids(asteroids);
    universe.build()
}

fn remaining_seconds(app: &mut App) -> Option<u64> {
    let now = app.world().resource::<SimulationTime>().now();
    app.world_mut()
        .query_filtered::<&Asteroid, bevy::prelude::With<InSector<Asteroid>>>()
        .iter(app.world())
        .next()
        .map(|x| now.remaining_time(x.despawn_timestamp).as_secs())
}

/// Asteroids always take the same way. If that way was too short, there wouldn't be any time to mine them.
#[rstest]
#[case::touches_the_top(Vec2::new(0.0, SECTOR_SIZE * 0.9899), Vec2::X)]
#[case::touches_the_top_fast(Vec2::new(0.0, SECTOR_SIZE * 0.9899), Vec2::X * 20.0)]
#[case::touches_the_bottom(Vec2::new(0.0, SECTOR_SIZE * -0.9899), Vec2::NEG_X)]
#[case::outside(Vec2::new(SECTOR_SIZE, SECTOR_SIZE), Vec2::new(1.0, -1.0))]
fn asteroids_which_only_touch_a_sector_come_back(
    #[case] position: Vec2,
    #[case] velocity: Vec2,
    #[values(SectorSize::SMALLEST, SectorSize::NORMAL, SectorSize::LARGEST)] size: SectorSize,
) {
    let mut app = create_universe(size, position * size.scale(), velocity);

    run_until(&mut app, 10, "the asteroid to leave", |app| {
        remaining_seconds(app).is_none()
    });
    run_until(&mut app, 100, "the asteroid to come back", |app| {
        remaining_seconds(app).is_some()
    });

    let shortest_way = 370.0 * size.scale();
    let expected = shortest_way / velocity.length();
    let remaining = remaining_seconds(&mut app).unwrap();
    assert!(remaining >= expected as u64 - 1, "{remaining} seconds");
}

const ORBIT: f32 = 200.0;

/// Two miners start next to the star, one for each of the ores. They only have enough space for a couple of pieces.
fn create_belt(belt: AsteroidBeltSaveData) -> App {
    let faction = PersistentFactionId::next();
    let mut universe = create_test_app();
    let mass = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO).with_mass(mass);
    let sector = universe.sectors.add(LEFT_SECTOR);
    sector.with_celestial(star).with_asteroid_belt(belt);
    for mined_ore in [IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID] {
        universe.ships.add(
            MOCK_MINING_SHIP_CONFIG_ID,
            left(50.0, 0.0),
            0.0,
            "Miner".to_string(),
            ShipBehaviorSaveData::AutoMine {
                mined_ore,
                state: AutoMineStateSaveData::Mining,
            },
            faction,
        );
    }
    universe.build()
}

fn ores_in_belt(app: &mut App) -> Vec<ItemId> {
    let mut belts = app.world_mut().query::<&AsteroidBelt>();
    let belt = belts.iter(app.world()).next();
    belt.map_or(Vec::new(), |x| x.ores().to_vec())
}

#[test]
fn belts_disappear_once_everything_is_mined() {
    let mut belt = iron_asteroid_belt(ORBIT, &[2, 2, 1]);
    belt.asteroids[2].manifest_id = COPPER_ASTEROID_ID;
    let mut app = create_belt(belt);
    app.update();
    assert_eq!(
        vec![IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID],
        ores_in_belt(&mut app)
    );

    run_until(&mut app, 200, "the copper to be mined", |app| {
        ores_in_belt(app) == [IRON_ORE_ITEM_ID]
    });
    run_until(&mut app, 2000, "the iron to be mined", |app| {
        ores_in_belt(app).is_empty()
    });

    // There's more than enough time for a normal asteroid to come back
    for _ in 0..20 {
        run_ticks(&mut app, 10);
        assert_eq!(None, remaining_seconds(&mut app));
    }
    let mut asteroids = app.world_mut().query::<&Asteroid>();
    assert_eq!(0, asteroids.iter(app.world()).count());
}

#[test]
fn asteroids_closer_to_the_star_are_faster() {
    let mut belt = iron_asteroid_belt(ORBIT, &[100, 100]);
    let distances = [ORBIT - 20.0, ORBIT + 20.0];
    for (asteroid, distance) in belt.asteroids.iter_mut().zip(distances) {
        asteroid.local_position = Vec2::X * distance;
    }
    let mut app = create_belt(belt);
    let ships: Vec<_> = app
        .world_mut()
        .query_filtered::<Entity, With<Ship>>()
        .iter(app.world())
        .collect();
    for ship in ships {
        app.world_mut().despawn(ship);
    }
    run_ticks(&mut app, 3000);

    let mut asteroids = app
        .world_mut()
        .query_filtered::<&SectorPosition, With<Asteroid>>();
    let positions = asteroids.iter(app.world()).map(|x| x.local_position);
    let mut positions: Vec<_> = positions.collect();
    positions.sort_by(|a, b| a.length().total_cmp(&b.length()));
    let [inner, outer] = positions[..] else {
        panic!("{positions:?}");
    };
    for (position, distance) in [inner, outer].into_iter().zip(distances) {
        assert!((position.length() - distance).abs() < 0.1, "{position}");
    }
    assert!(
        inner.to_angle() > outer.to_angle() + 0.05,
        "{inner} {outer}"
    );
    assert!(outer.to_angle() > 0.1);
}
