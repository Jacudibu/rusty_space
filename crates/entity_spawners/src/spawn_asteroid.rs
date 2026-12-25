use bevy::math::Vec2;
use bevy::prelude::{Commands, Name, Rot2};
use common::components::constant_velocity::ConstantVelocity;
use common::components::{Asteroid, InSector, SelectableEntity};
use common::simulation_time::SimulationTimestamp;
use common::simulation_transform::{SimulationScale, SimulationTransform};
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::{AsteroidEntity, SectorEntity};
use common::types::persistent_entity_id::PersistentAsteroidId;
use game_data::{AsteroidDataId, AsteroidManifest};
use leafwing_manifest::manifest::Manifest;

#[allow(clippy::too_many_arguments)]
pub fn spawn_asteroid(
    commands: &mut Commands,
    asteroid_id_map: &mut AsteroidIdMap,
    asteroid_id: PersistentAsteroidId,
    asteroid_data_id: AsteroidDataId,
    asteroid_manifest: &AsteroidManifest,
    global_pos: Vec2,
    sector: SectorEntity,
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
            SimulationTransform::new(global_pos, Rot2::radians(rotation)),
            SimulationScale::from(scale),
            asteroid,
            InSector::<Asteroid>::new(sector),
        ))
        .id();

    asteroid_id_map.insert(asteroid_id, AsteroidEntity::from(entity));
    AsteroidEntity::from(entity)
}
