use crate::constants;
use crate::simulation_time::SimulationTimestamp;
use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentAsteroidId};
use bevy::prelude::{Component, FloatExt};
use game_data::{AsteroidDataId, ItemId};
use serde::{Deserialize, Serialize};

/// Marker Component for Asteroids.
/// Asteroids are rocks that idly float through space and can be mined for the precious resources they may carry.
#[derive(Component)]
pub struct Asteroid {
    persistent_id: PersistentAsteroidId,
    manifest_id: AsteroidDataId,
    /// How much ore does this asteroid have when freshly spawned?
    pub ore_max: u32,
    /// How much ore is remaining in this asteroid
    pub ore_remaining: u32,
    /// Which item can be mined from this asteroid?
    pub ore_item_id: ItemId,
    /// When will this asteroid reach the edge of the sector and despawn?
    /// Those in an [AsteroidBelt](super::AsteroidBelt) never do.
    pub despawn_timestamp: SimulationTimestamp,
    origin: AsteroidOrigin,
}

/// What an asteroid would be without any [upgrades](super::GeneratorUpgrades). That's what they are based on once it comes back.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct AsteroidOrigin {
    pub manifest_id: AsteroidDataId,
    pub ore_item_id: ItemId,
    pub ore_max: u32,
}

/// Asteroids which were fully mined or have left their sector are still visible for a moment.
/// They aren't part of the sector anymore, so nobody is able to interact with them.
#[derive(Component)]
#[component(immutable)]
pub struct DespawningAsteroid {
    pub despawn_at: SimulationTimestamp,
}

impl ComponentWithPersistentId<Asteroid> for Asteroid {
    #[inline]
    fn id(&self) -> PersistentAsteroidId {
        self.persistent_id
    }
}

impl Asteroid {
    pub fn new(
        id: PersistentAsteroidId,
        manifest_id: AsteroidDataId,
        ore_item_id: ItemId,
        ore: u32,
        ore_max: u32,
        despawn_timestamp: SimulationTimestamp,
    ) -> Self {
        Self {
            persistent_id: id,
            manifest_id,
            ore_remaining: ore,
            ore_max,
            ore_item_id,
            despawn_timestamp,
            origin: AsteroidOrigin {
                manifest_id,
                ore_item_id,
                ore_max,
            },
        }
    }

    /// For asteroids that used to be something else before they entered the sector.
    #[must_use]
    pub fn with_origin(self, origin: AsteroidOrigin) -> Self {
        Self { origin, ..self }
    }

    pub fn origin(&self) -> AsteroidOrigin {
        self.origin
    }

    /// None if it's still the same.
    pub fn changed_origin(&self) -> Option<AsteroidOrigin> {
        let current = AsteroidOrigin {
            manifest_id: self.manifest_id,
            ore_item_id: self.ore_item_id,
            ore_max: self.ore_max,
        };
        (self.origin != current).then_some(self.origin)
    }

    pub fn manifest_id(&self) -> AsteroidDataId {
        self.manifest_id
    }

    /// Rich asteroids may be a lot larger than [LARGE], there's no limit.
    pub fn scale_depending_on_current_ore_volume(&self) -> f32 {
        const EMPTY: f32 = 0.3;
        /// The largest ones, unless somebody has changed how rich they are.
        const LARGE: f32 = 1.5;
        let t = self.ore_remaining as f32 / constants::ASTEROID_ORE_RANGE.end as f32;

        EMPTY.lerp(LARGE, t)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{IRON_ASTEROID_ID, IRON_ORE_ITEM_ID};
    use rstest::rstest;

    #[rstest]
    #[case::empty(0, 500, 0.3)]
    #[case::small(250, 250, 0.9)]
    #[case::large(500, 500, 1.5)]
    #[case::rich(2_000, 2_000, 5.1)]
    #[case::rich_and_partially_mined(500, 2_000, 1.5)]
    fn size_only_depends_on_the_remaining_ore(
        #[case] ore: u32,
        #[case] ore_max: u32,
        #[case] expected: f32,
    ) {
        let asteroid = Asteroid::new(
            PersistentAsteroidId::next(),
            IRON_ASTEROID_ID,
            IRON_ORE_ITEM_ID,
            ore,
            ore_max,
            SimulationTimestamp::MAX,
        );
        let scale = asteroid.scale_depending_on_current_ore_volume();
        assert!((expected - scale).abs() < 0.001, "{scale}");
    }
}
