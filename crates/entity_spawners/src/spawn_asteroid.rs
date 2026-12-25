use bevy::math::Vec2;
use bevy::prelude::{Commands, Name};
use common::components::constant_velocity::ConstantVelocity;
use common::components::{Asteroid, InSector, Rotation, SelectableEntity, SimulationScale};
use common::simulation_time::SimulationTimestamp;
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::AsteroidEntity;
use common::types::persistent_entity_id::PersistentAsteroidId;
use common::types::sector_position::SectorPosition;
use game_data::{AsteroidDataId, AsteroidManifest};
use leafwing_manifest::manifest::Manifest;

#[allow(clippy::too_many_arguments)]
pub fn spawn_asteroid(
    commands: &mut Commands,
    asteroid_id_map: &mut AsteroidIdMap,
    asteroid_id: PersistentAsteroidId,
    asteroid_data_id: AsteroidDataId,
    asteroid_manifest: &AsteroidManifest,
    position: SectorPosition,
    velocity: Vec2,
    ore_current: u32,
    ore_max: u32,
    rotation: f32,
    angular_velocity: f32,
    despawn_at: SimulationTimestamp,
) -> AsteroidEntity {
    let manifest = asteroid_manifest.get(asteroid_data_id).unwrap();
    let asteroid = Asteroid::new(
        asteroid_id,
        asteroid_data_id,
        manifest.material,
        ore_current,
        ore_max,
        despawn_at,
    );
    let scale = asteroid.scale_depending_on_current_ore_volume();

    let entity = commands
        .spawn((
            Name::new(manifest.name.clone()),
            SelectableEntity::Asteroid(asteroid_data_id),
            ConstantVelocity::new(velocity, angular_velocity),
            position,
            Rotation::from_radians(rotation),
            SimulationScale::from(scale),
            asteroid,
            InSector::<Asteroid>::new(position.sector),
        ))
        .id();

    asteroid_id_map.insert(asteroid_id, AsteroidEntity::from(entity));
    AsteroidEntity::from(entity)
}
