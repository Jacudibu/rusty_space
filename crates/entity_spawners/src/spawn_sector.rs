use crate::spawn_asteroid::{spawn_asteroid, spawn_asteroid_belt};
use crate::spawn_celestial::spawn_celestial;
use crate::spawn_generator::spawn_generator;
use bevy::prelude::{Commands, Name};
use common::components::{
    Owner, RespawningAsteroidData, Sector, SectorWithAsteroids, SectorWithCelestials,
};
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::{AsteroidIdMap, CelestialIdMap, GeneratorIdMap};
use common::types::entity_wrappers::SectorEntity;
use common::types::map_layout::MapLayout;
use common::types::sector_position::SectorPosition;
use game_data::AsteroidManifest;
use persistence::data::SectorSaveData;

#[allow(clippy::too_many_arguments)]
pub fn spawn_sector(
    commands: &mut Commands,
    map_layout: &MapLayout,
    data: &SectorSaveData,
    generator_id_map: &mut GeneratorIdMap,
    asteroid_id_map: &mut AsteroidIdMap,
    celestial_id_map: &mut CelestialIdMap,
    asteroid_manifest: &AsteroidManifest,
    simulation_time: &SimulationTime,
) -> SectorEntity {
    let coordinate = data.coordinate;
    let features = &data.features;
    let entity_commands = commands.spawn((
        Name::new(format!("[{},{}]", coordinate.x, coordinate.y)),
        Sector::new(coordinate, data.position, data.size, map_layout),
    ));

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
                SectorPosition::new(sector, x.position),
                x.velocity,
                x.ore_current,
                x.ore_max,
                x.rotation,
                x.angular_velocity,
                x.lifetime,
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
        for celestial_data in &celestials.celestials {
            spawn_celestial(
                commands,
                celestial_id_map,
                celestial_data,
                sector,
                center_mass,
                simulation_time,
            );
        }

        commands
            .entity(sector_entity)
            .insert(SectorWithCelestials::new(celestials.center_mass));

        if let Some(belt) = &celestials.asteroid_belt {
            spawn_asteroid_belt(
                commands,
                asteroid_id_map,
                belt,
                asteroid_manifest,
                sector,
                &celestials.center_mass,
                simulation_time,
            );
        }
    }

    let generator = spawn_generator(
        commands,
        &data.generator,
        sector,
        features.celestials.as_ref().map(|x| &x.center_mass),
        simulation_time,
    );
    generator_id_map.insert(coordinate, generator);
    if let Some(faction_id) = data.owner {
        for entity in [sector_entity, generator.into()] {
            commands.entity(entity).insert(Owner { faction_id });
        }
    }

    sector
}
