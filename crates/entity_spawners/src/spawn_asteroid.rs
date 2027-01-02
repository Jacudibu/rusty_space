use crate::orbit::create_orbit;
use bevy::math::Vec2;
use bevy::prelude::{Commands, Name};
use common::components::constant_velocity::ConstantVelocity;
use common::components::{
    Asteroid, AsteroidBelt, AsteroidOrigin, InSector, Rotation, SelectableEntity, SimulationScale,
};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::{AsteroidEntity, SectorEntity};
use common::types::persistent_entity_id::PersistentAsteroidId;
use common::types::sector_position::SectorPosition;
use game_data::{AsteroidDataId, AsteroidManifest};
use persistence::data::AsteroidBeltSaveData;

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
    origin: Option<AsteroidOrigin>,
) -> AsteroidEntity {
    let manifest = asteroid_manifest.get(&asteroid_data_id).unwrap();
    let mut asteroid = Asteroid::new(
        asteroid_id,
        asteroid_data_id,
        manifest.material,
        ore_current,
        ore_max,
        despawn_at,
    );
    if let Some(origin) = origin {
        asteroid = asteroid.with_origin(origin);
    }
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

/// None of these ever leaves its sector, they move around the star just like everything else in there.
pub(crate) fn spawn_asteroid_belt(
    commands: &mut Commands,
    asteroid_id_map: &mut AsteroidIdMap,
    data: &AsteroidBeltSaveData,
    asteroid_manifest: &AsteroidManifest,
    sector: SectorEntity,
    center_mass: &CelestialMass,
    simulation_time: &SimulationTime,
) {
    for x in &data.asteroids {
        let entity = spawn_asteroid(
            commands,
            asteroid_id_map,
            x.id,
            x.manifest_id,
            asteroid_manifest,
            SectorPosition::new(sector, x.local_position),
            Vec2::ZERO,
            x.ore_current,
            x.ore_max,
            x.rotation,
            x.angular_velocity,
            SimulationTimestamp::MAX,
            None,
        );
        let orbit = create_orbit(x.orbit, x.local_position, center_mass, simulation_time);
        commands.entity(entity.into()).insert(orbit);
    }

    let ores = (data.asteroids.iter()).map(|x| asteroid_manifest[x.manifest_id].material);
    if let Some(belt) = AsteroidBelt::new(data.area, ores) {
        commands.entity(sector.into()).insert(belt);
    }
}
