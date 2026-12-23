use crate::spawn_asteroid::spawn_asteroid;
use crate::spawn_celestial::spawn_celestial;
use bevy::prelude::{Commands, Name, Vec2};
use common::components::{
    Owner, RespawningAsteroidData, Sector, SectorWithAsteroids, SectorWithCelestials,
};
use common::simulation_transform::SimulationTransform;
use common::types::entity_id_map::{AsteroidIdMap, CelestialIdMap};
use common::types::entity_wrappers::SectorEntity;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sprite_handles::SpriteHandles;
use game_data::AsteroidManifest;
use hexx::{Hex, HexLayout};
use persistence::data::SectorFeatureSaveData;

#[allow(clippy::too_many_arguments)]
pub fn spawn_sector(
    commands: &mut Commands,
    layout: &HexLayout,
    coordinate: Hex,
    features: &SectorFeatureSaveData, // Create a feature list if we ever want to spawn sectors from something else than save data, but for now that's enough
    sprites: &SpriteHandles,
    asteroid_id_map: &mut AsteroidIdMap,
    celestial_id_map: &mut CelestialIdMap,
    asteroid_manifest: &AsteroidManifest,
    owner: Option<PersistentFactionId>,
) -> SectorEntity {
    let position = layout.hex_to_world_pos(coordinate);

    let simulation_transform =
        SimulationTransform::from_translation(Vec2::new(position.x, position.y));

    let mut entity_commands = commands.spawn((
        Name::new(format!("[{},{}]", coordinate.x, coordinate.y)),
        Sector::new(coordinate, position),
        simulation_transform.as_bevy_transform(0.0),
        simulation_transform,
    ));

    if let Some(owner) = owner {
        entity_commands.insert(Owner { faction_id: owner });
    }

    let sector_entity = entity_commands.id();
    let sector = SectorEntity::from(sector_entity);

    if let Some(asteroids) = &features.asteroids {
        let mut component = SectorWithAsteroids::new(
            asteroids.average_velocity,
            asteroids.asteroid_materials.clone(),
        );

        for x in &asteroids.live_asteroids {
            spawn_asteroid(
                commands,
                asteroid_id_map,
                x.id,
                x.manifest_id,
                asteroid_manifest,
                x.position,
                &mut component,
                sector,
                x.velocity,
                x.ore_current,
                x.ore_max,
                x.rotation,
                x.angular_velocity,
                x.lifetime,
                false,
            );
        }

        for x in &asteroids.respawning_asteroids {
            component.add_respawning_asteroid(
                asteroid_manifest[x.manifest_id].material,
                RespawningAsteroidData {
                    id: x.id,
                    item_id: x.manifest_id,
                    ore_max: x.ore_max,
                    local_respawn_position: x.position,
                    velocity: x.velocity,
                    angular_velocity: x.angular_velocity,
                    timestamp: x.timestamp,
                },
            );
        }

        commands.entity(sector_entity).insert(component);
    }

    if let Some(celestials) = &features.celestials {
        let center_mass = Some(celestials.center_mass);
        let mut component = SectorWithCelestials::new(celestials.center_mass);

        for celestial_data in &celestials.celestials {
            spawn_celestial(
                commands,
                &mut component,
                celestial_id_map,
                sprites,
                celestial_data,
                position,
                sector,
                center_mass,
            );
        }

        commands.entity(sector_entity).insert(component);
    }

    sector
}
