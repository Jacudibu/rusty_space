//! Runs entire simulations to verify that asteroids never get lost on their way through a sector.

mod helpers;

use bevy::prelude::{App, Vec2};
use common::components::{Asteroid, InSector};
use common::constants::SECTOR_SIZE;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::persistent_entity_id::PersistentAsteroidId;
use common::types::sector_size::SectorSize;
use game_data::{IRON_ASTEROID_ID, IRON_ORE_ITEM_ID};
use helpers::*;
use persistence::data::AsteroidSaveData;
use rstest::rstest;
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
