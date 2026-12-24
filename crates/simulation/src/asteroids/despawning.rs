use crate::asteroids::respawning;
use bevy::prelude::{Commands, Entity, MessageReader, Query, Res, ResMut, Vec2, error};
use common::components::constant_velocity::ConstantVelocity;
use common::components::{
    Asteroid, DespawningAsteroid, InSector, RespawningAsteroidData, Sector, SectorWithAsteroids,
};
use common::constants;
use common::events::asteroid_was_fully_mined_event::AsteroidWasFullyMinedEvent;
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::simulation_transform::SimulationTransform;
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::AsteroidEntity;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::ComponentWithPersistentId;

/// Asteroids stay around for a moment, so they are able to fade out.
const DESPAWN_DURATION: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

pub fn on_asteroid_was_fully_mined(
    mut events: MessageReader<AsteroidWasFullyMinedEvent>,
    mut commands: Commands,
    asteroids: Query<(
        &InSector<Asteroid>,
        &Asteroid,
        &ConstantVelocity,
        &SimulationTransform,
    )>,
    mut sectors_with_asteroids: Query<(&Sector, &mut SectorWithAsteroids)>,
    map_layout: Res<MapLayout>,
    simulation_time: Res<SimulationTime>,
) {
    let now = simulation_time.now();

    for event in events.read() {
        let Ok((in_sector, asteroid, velocity, transform)) = asteroids.get(event.asteroid.into())
        else {
            // This event is surprisingly late to the party! It might have already left the sector.
            continue;
        };

        let Ok((sector, mut asteroid_component)) =
            sectors_with_asteroids.get_mut(in_sector.sector().into())
        else {
            error!("{:?} isn't inside an asteroid sector!", event.asteroid);
            continue;
        };

        let local_respawn_position =
            respawning::calculate_local_asteroid_respawn_position_asteroid_was_mined(
                map_layout.hex_edge_vertices,
                transform.translation - sector.world_pos,
                velocity.velocity(),
            );

        start_despawning(
            &mut commands,
            now,
            event.asteroid,
            &mut asteroid_component,
            asteroid,
            velocity,
            local_respawn_position,
        );
    }
}

/// Needs to run before [spawning::spawn_asteroids_for_new_sector] in order to ensure no new asteroids are spawned which aren't yet synced.
/// Technically this doesn't need to run every frame, given the super slow speed of asteroids.
pub fn make_asteroids_disappear_when_they_leave_sector(
    mut commands: Commands,
    asteroids: Query<(
        Entity,
        &InSector<Asteroid>,
        &Asteroid,
        &ConstantVelocity,
        &SimulationTransform,
    )>,
    mut sectors_with_asteroids: Query<(&Sector, &mut SectorWithAsteroids)>,
    simulation_time: Res<SimulationTime>,
) {
    let now = simulation_time.now();

    for (entity, in_sector, asteroid, velocity, transform) in &asteroids {
        if now.has_not_passed(asteroid.despawn_timestamp) {
            continue;
        }

        let Ok((sector, mut asteroid_component)) =
            sectors_with_asteroids.get_mut(in_sector.sector().into())
        else {
            error!("{entity:?} isn't inside an asteroid sector!");
            continue;
        };

        let local_respawn_position =
            respawning::calculate_local_asteroid_respawn_position_asteroid_left_sector(
                transform.translation - sector.world_pos,
            );

        start_despawning(
            &mut commands,
            now,
            entity.into(),
            &mut asteroid_component,
            asteroid,
            velocity,
            local_respawn_position,
        );
    }
}

/// From now on, nobody is able to find this asteroid anymore, as it isn't part of the sector.
fn start_despawning(
    commands: &mut Commands,
    now: CurrentSimulationTimestamp,
    asteroid_entity: AsteroidEntity,
    feature: &mut SectorWithAsteroids,
    asteroid: &Asteroid,
    velocity: &ConstantVelocity,
    local_respawn_position: Vec2,
) {
    feature
        .asteroid_respawns
        .get_mut(&asteroid.ore_item_id)
        .unwrap()
        .push(std::cmp::Reverse(RespawningAsteroidData::new(
            asteroid,
            velocity,
            local_respawn_position,
        )));

    commands
        .entity(asteroid_entity.into())
        .remove::<InSector<Asteroid>>()
        .insert(DespawningAsteroid {
            despawn_at: now.add_milliseconds(DESPAWN_DURATION),
        });
}

pub fn despawn_asteroids(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut asteroid_id_map: ResMut<AsteroidIdMap>,
    asteroids: Query<(Entity, &Asteroid, &DespawningAsteroid)>,
) {
    let now = simulation_time.now();

    for (entity, asteroid, despawning) in &asteroids {
        if now.has_passed(despawning.despawn_at) {
            asteroid_id_map.remove_by_id(&asteroid.id());
            commands.entity(entity).despawn();
        }
    }
}
