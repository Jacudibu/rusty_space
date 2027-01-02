use crate::asteroids::respawning;
use bevy::prelude::{Commands, Entity, Has, MessageReader, Query, Res, ResMut, Vec2, With, error};
use common::components::constant_velocity::ConstantVelocity;
use common::components::{
    Asteroid, AsteroidBelt, ConstantOrbit, DespawningAsteroid, InSector, RespawningAsteroidData,
    Sector, SectorContents, SectorWithAsteroids,
};
use common::constants;
use common::events::AsteroidWasFullyMinedEvent;
use common::sector_upgrades::SectorUpgrades;
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::AsteroidEntity;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use game_data::UpgradeEffect;

/// Asteroids stay around for a moment, so they are able to fade out.
const DESPAWN_DURATION: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

#[allow(clippy::type_complexity)]
pub fn on_asteroid_was_fully_mined(
    mut events: MessageReader<AsteroidWasFullyMinedEvent>,
    mut commands: Commands,
    asteroids: Query<
        (
            &SectorPosition,
            &Asteroid,
            &ConstantVelocity,
            Has<ConstantOrbit>,
        ),
        With<InSector<Asteroid>>,
    >,
    mut sectors_with_asteroids: Query<(&Sector, &mut SectorWithAsteroids)>,
    map_layout: Res<MapLayout>,
    simulation_time: Res<SimulationTime>,
) {
    let now = simulation_time.now();

    for event in events.read() {
        let Ok((position, asteroid, velocity, is_in_belt)) = asteroids.get(event.asteroid.into())
        else {
            // This event is surprisingly late to the party! It might have already left the sector.
            continue;
        };

        if is_in_belt {
            // It's gone for good
            fade_out(&mut commands, now, event.asteroid);
            continue;
        }

        let Ok((sector, mut asteroid_component)) =
            sectors_with_asteroids.get_mut(position.sector.into())
        else {
            error!("{:?} isn't inside an asteroid sector!", event.asteroid);
            continue;
        };

        let local_respawn_position =
            respawning::calculate_local_asteroid_respawn_position_asteroid_was_mined(
                map_layout.edges_of(sector.size),
                position.local_position,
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

/// The orbit of a belt is free again as soon as there's nothing left of it. Miners also need to know what's still there.
///
/// Needs to run after [on_asteroid_was_fully_mined], so that the asteroid isn't part of the sector anymore.
pub fn update_asteroid_belts(
    mut events: MessageReader<AsteroidWasFullyMinedEvent>,
    mut commands: Commands,
    positions: Query<&SectorPosition>,
    belts: Query<(&AsteroidBelt, Option<&SectorContents<Asteroid>>)>,
    asteroids: Query<&Asteroid>,
) {
    for event in events.read() {
        let Ok(position) = positions.get(event.asteroid.into()) else {
            continue;
        };
        let sector = position.sector.into();
        let Ok((belt, contents)) = belts.get(sector) else {
            continue;
        };

        let remaining = contents.into_iter().flat_map(|x| x.iter());
        let remaining = remaining.filter_map(|x| asteroids.get(x.into()).ok());
        let remaining = remaining.map(|x| x.ore_item_id);
        match AsteroidBelt::new(belt.area(), remaining) {
            Some(belt) => commands.entity(sector).insert(belt),
            None => commands.entity(sector).remove::<AsteroidBelt>(),
        };
    }
}

/// Needs to run before [spawning::spawn_asteroids_for_new_sector] in order to ensure no new asteroids are spawned which aren't yet synced.
/// Technically this doesn't need to run every frame, given the super slow speed of asteroids.
pub fn make_asteroids_disappear_when_they_leave_sector(
    mut commands: Commands,
    asteroids: Query<
        (Entity, &SectorPosition, &Asteroid, &ConstantVelocity),
        With<InSector<Asteroid>>,
    >,
    mut sectors_with_asteroids: Query<&mut SectorWithAsteroids>,
    simulation_time: Res<SimulationTime>,
) {
    let now = simulation_time.now();

    for (entity, position, asteroid, velocity) in &asteroids {
        if now.has_not_passed(asteroid.despawn_timestamp) {
            continue;
        }

        let Ok(mut asteroid_component) = sectors_with_asteroids.get_mut(position.sector.into())
        else {
            error!("{entity:?} isn't inside an asteroid sector!");
            continue;
        };

        let local_respawn_position =
            respawning::calculate_local_asteroid_respawn_position_asteroid_left_sector(
                position.local_position,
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

/// All of them disappear at once, but they are going to come back at the same time and place as if they had just left the sector.
/// Until then, [respawning::respawn_asteroids] keeps them away.
pub fn deflect_asteroids(
    mut commands: Commands,
    mut sectors: Query<(
        Entity,
        &Sector,
        &mut SectorWithAsteroids,
        &SectorContents<Asteroid>,
    )>,
    asteroids: Query<(&SectorPosition, &Asteroid, &ConstantVelocity)>,
    upgrades: SectorUpgrades,
    map_layout: Res<MapLayout>,
    simulation_time: Res<SimulationTime>,
) {
    for (entity, sector, mut asteroid_component, contents) in &mut sectors {
        if !upgrades.is_active(entity.into(), UpgradeEffect::RemoveAsteroids) {
            continue;
        }
        let edges = map_layout.edges_of(sector.size);
        for asteroid_entity in contents.iter() {
            let Ok((position, asteroid, velocity)) = asteroids.get(asteroid_entity.into()) else {
                continue;
            };
            let respawn_position =
                respawning::calculate_local_asteroid_respawn_position_asteroid_was_mined(
                    edges,
                    position.local_position,
                    velocity.velocity(),
                );
            start_despawning(
                &mut commands,
                simulation_time.now(),
                asteroid_entity,
                &mut asteroid_component,
                asteroid,
                velocity,
                respawn_position,
            );
        }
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
        .get_mut(&asteroid.origin().ore_item_id)
        .unwrap()
        .push(std::cmp::Reverse(RespawningAsteroidData::new(
            asteroid,
            velocity,
            local_respawn_position,
        )));

    fade_out(commands, now, asteroid_entity);
}

/// The asteroid isn't part of its sector anymore.
fn fade_out(commands: &mut Commands, now: CurrentSimulationTimestamp, asteroid: AsteroidEntity) {
    commands
        .entity(asteroid.into())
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
