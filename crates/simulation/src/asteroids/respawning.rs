use bevy::math::Vec2;
use bevy::prelude::{Commands, Entity, Query, Res, ResMut};
use common::components::{AsteroidOrigin, RespawningAsteroidData, Sector, SectorWithAsteroids};
use common::constants;
use common::sector_upgrades::SectorUpgrades;
use common::shared_logic::{
    calculate_milliseconds_until_asteroid_leaves_hexagon, find_asteroid_exit,
};
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::AsteroidIdMap;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use entity_spawners::spawn_asteroid::spawn_asteroid;
use game_data::{AsteroidManifest, UpgradeEffect};
use std::cmp::Reverse;

#[allow(clippy::too_many_arguments)]
pub fn respawn_asteroids(
    mut commands: Commands,
    mut asteroid_id_map: ResMut<AsteroidIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    asteroid_manifest: Res<AsteroidManifest>,
    mut sectors_with_asteroids: Query<(Entity, &Sector, &mut SectorWithAsteroids)>,
    simulation_time: Res<SimulationTime>,
    map_layout: Res<MapLayout>,
    upgrades: SectorUpgrades,
    seed: Res<UniverseSeed>,
) {
    let now = simulation_time.now();

    // Asteroids receive new ids, which should be the same ones on every machine
    let sectors = sectors_with_asteroids
        .iter_mut()
        .sort_unstable_by_key::<&Sector, _>(|x| (x.coordinate.x, x.coordinate.y));

    for (entity, sector, mut asteroid_component) in sectors {
        let edges = map_layout.edges_of(sector.size);
        let is_deflected = upgrades.is_active(entity.into(), UpgradeEffect::RemoveAsteroids);
        let additional_ore = upgrades.bonus(entity.into(), UpgradeEffect::OreInAsteroids);
        let transmutation = upgrades.transmutation(entity.into());

        for ore_item_id in asteroid_component.asteroid_types().clone() {
            let Some(queue) = asteroid_component.asteroid_respawns.get_mut(&ore_item_id) else {
                continue;
            };
            while queue.peek().is_some_and(|x| now.has_passed(x.0.timestamp))
                && let Some(Reverse(next)) = queue.pop()
            {
                let local_position = move_closer_to_center(
                    edges,
                    sector.size,
                    next.local_respawn_position,
                    next.velocity,
                );
                let millis_until_asteroid_leaves_again =
                    calculate_milliseconds_until_asteroid_leaves_hexagon(
                        edges,
                        local_position,
                        next.velocity,
                    );
                let leaves_at = next.timestamp + millis_until_asteroid_leaves_again;

                if is_deflected {
                    // It gets another chance at the time when it would have left the sector and come back. That way they don't
                    // all show up at once if the deflector stops.
                    let lifetime = millis_until_asteroid_leaves_again as f32 / 1000.0;
                    let exit = local_position + next.velocity * lifetime;
                    queue.push(Reverse(RespawningAsteroidData {
                        local_respawn_position:
                            calculate_local_asteroid_respawn_position_asteroid_left_sector(exit),
                        timestamp: leaves_at + constants::ASTEROID_RESPAWN_TIME,
                        ..next
                    }));
                    continue;
                }

                let id = next_ids.asteroid();
                let mut kind = next.item_id;
                if let Some((ore, percent)) = transmutation
                    && ore != ore_item_id
                    && let Some(asteroid) = asteroid_manifest.made_of(&ore)
                    && seed.happens_to_asteroid(id, percent, RandomNumbersFor::Transmutation)
                {
                    kind = asteroid;
                }
                let ore = u64::from(next.ore_max) * u64::from(100 + additional_ore) / 100;
                let ore = u32::try_from(ore).unwrap_or(u32::MAX);

                spawn_asteroid(
                    &mut commands,
                    &mut asteroid_id_map,
                    id,
                    kind,
                    &asteroid_manifest,
                    SectorPosition::new(entity.into(), local_position),
                    next.velocity,
                    ore,
                    ore,
                    next.angular_velocity * std::f32::consts::PI * 1000.0,
                    next.angular_velocity,
                    leaves_at,
                    Some(AsteroidOrigin {
                        manifest_id: next.item_id,
                        ore_item_id,
                        ore_max: next.ore_max,
                    }),
                );
            }
        }
    }
}

/// Asteroids always take the same way through their sector. If that way only touched a corner, they would disappear
/// again right after they appeared, every single time. So in that case, they enter the sector closer to its center.
fn move_closer_to_center(
    local_hexagon_edges: [[Vec2; 2]; 6],
    size: SectorSize,
    local_respawn_position: Vec2,
    velocity: Vec2,
) -> Vec2 {
    let direction = velocity.normalize_or_zero();
    let closest_to_center =
        local_respawn_position - direction * local_respawn_position.dot(direction);
    let distance = closest_to_center.length();
    let max_distance = size.asteroid_area_radius();
    if distance <= max_distance {
        return local_respawn_position;
    }

    let closest_to_center = closest_to_center * (max_distance / distance);
    find_asteroid_exit(local_hexagon_edges, closest_to_center, -velocity)
        .unwrap_or(closest_to_center)
}

pub fn calculate_local_asteroid_respawn_position_asteroid_was_mined(
    local_hexagon_edges: [[Vec2; 2]; 6],
    local_current_position: Vec2,
    velocity: Vec2,
) -> Vec2 {
    if let Some(exit) = find_asteroid_exit(local_hexagon_edges, local_current_position, velocity) {
        -exit
    } else {
        // Super rare edge case when asteroid was mined right on sector edge
        calculate_local_asteroid_respawn_position_asteroid_left_sector(local_current_position)
    }
}

pub fn calculate_local_asteroid_respawn_position_asteroid_left_sector(
    local_current_position: Vec2,
) -> Vec2 {
    Vec2::new(-local_current_position.x, -local_current_position.y)
}

#[cfg(test)]
mod test {
    use super::*;
    use common::constants::{ASTEROID_AREA_RADIUS, SECTOR_SIZE};
    use common::simulation_time::Milliseconds;
    use rstest::rstest;

    const VELOCITY: f32 = 1.5;

    #[rstest]
    #[case::smallest(SectorSize::SMALLEST)]
    #[case::normal(SectorSize::NORMAL)]
    #[case::largest(SectorSize::LARGEST)]
    fn asteroids_which_only_touch_a_sector_enter_it_closer_to_the_center(#[case] size: SectorSize) {
        let layout = MapLayout::default();
        let edges = layout.edges_of(size);
        let min_lifetime = (200_000.0 * size.scale()) as Milliseconds;

        for angle in 0..360 {
            let direction = Vec2::from_angle((angle as f32).to_radians());
            for corner in edges.map(|[corner, _]| corner) {
                let position = corner * 0.9999;
                let entry = move_closer_to_center(edges, size, position, direction * VELOCITY);

                // It still appears at the border, flies into the same direction, and needs some time for its way
                let lifetime = calculate_milliseconds_until_asteroid_leaves_hexagon(
                    edges,
                    entry,
                    direction * VELOCITY,
                );
                if entry != position {
                    assert!(!layout.is_within_sector(size, entry * 1.02), "{angle}");
                }
                if entry != position || position.dot(direction) < 0.0 {
                    assert!(lifetime > min_lifetime, "{angle}: {lifetime}");
                }
            }
        }
    }

    #[test]
    fn everyone_else_stays_where_they_are() {
        let size = SectorSize::NORMAL;
        let edges = MapLayout::default().edges_of(size);
        for position in [
            Vec2::new(-SECTOR_SIZE, 0.0),
            Vec2::new(-SECTOR_SIZE, ASTEROID_AREA_RADIUS),
            Vec2::new(-SECTOR_SIZE, -ASTEROID_AREA_RADIUS),
        ] {
            let result = move_closer_to_center(edges, size, position, Vec2::new(VELOCITY, 0.0));
            assert_eq!(position, result);
        }
    }
}
