use crate::components::Asteroid;
use crate::components::constant_velocity::ConstantVelocity;
use crate::constants;
use crate::simulation_time::SimulationTimestamp;
use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentAsteroidId};
use bevy::math::Vec2;
use bevy::platform::collections::HashMap;
use bevy::prelude::Component;
use game_data::{AsteroidDataId, ItemId};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A sector with this component features small asteroids floating through it.
/// Those which are around right now are part of its [SectorContents](super::SectorContents).
#[derive(Component)]
pub struct SectorWithAsteroids {
    average_velocity: Vec2,

    /// The kind of materials which can be found in asteroids within this sector. These should never change during runtime.
    asteroid_materials: Vec<ItemId>,

    /// Contains individual collections of the respawning asteroids for all `asteroid_materials`
    pub asteroid_respawns: HashMap<ItemId, BinaryHeap<std::cmp::Reverse<RespawningAsteroidData>>>,
}

impl SectorWithAsteroids {
    #[must_use]
    pub fn new(average_velocity: Vec2, asteroid_materials: Vec<ItemId>) -> Self {
        Self {
            average_velocity,
            asteroid_respawns: HashMap::from_iter(
                asteroid_materials
                    .iter()
                    .map(|id| (*id, Default::default())),
            ),
            asteroid_materials,
        }
    }

    #[inline]
    #[must_use]
    #[allow(dead_code)]
    pub fn average_velocity(&self) -> &Vec2 {
        &self.average_velocity
    }

    #[inline]
    #[must_use]
    pub fn asteroid_types(&self) -> &Vec<ItemId> {
        &self.asteroid_materials
    }

    /// Adds an asteroid that's going to respawn at some point.
    pub fn add_respawning_asteroid(&mut self, material: ItemId, data: RespawningAsteroidData) {
        self.asteroid_respawns
            .entry(material)
            .or_default()
            .push(std::cmp::Reverse(data));
    }
}

#[derive(Copy, Clone)]
pub struct RespawningAsteroidData {
    pub id: PersistentAsteroidId,
    pub item_id: AsteroidDataId,
    pub ore_max: u32,
    pub local_respawn_position: Vec2,
    pub velocity: Vec2,
    pub angular_velocity: f32,
    pub timestamp: SimulationTimestamp,
}

impl RespawningAsteroidData {
    /// Whatever upgrades have done to it is gone.
    pub fn new(
        value: &Asteroid,
        velocity: &ConstantVelocity,
        local_respawn_position: Vec2,
    ) -> Self {
        Self {
            id: value.id(),
            item_id: value.origin().manifest_id,
            ore_max: value.origin().ore_max,
            local_respawn_position,
            timestamp: value.despawn_timestamp + constants::ASTEROID_RESPAWN_TIME,
            velocity: velocity.velocity(),
            angular_velocity: velocity.sprite_rotation(),
        }
    }
}

impl Eq for RespawningAsteroidData {}

impl PartialEq<Self> for RespawningAsteroidData {
    fn eq(&self, other: &Self) -> bool {
        other.id == self.id
    }
}

impl PartialOrd<Self> for RespawningAsteroidData {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RespawningAsteroidData {
    fn cmp(&self, other: &Self) -> Ordering {
        self.timestamp
            .cmp(&other.timestamp)
            .then_with(|| self.id.cmp(&other.id))
    }
}
