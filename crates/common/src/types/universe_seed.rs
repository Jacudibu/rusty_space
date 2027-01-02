use crate::types::persistent_entity_id::{
    PersistentAsteroidId, PersistentShipId, PersistentStationId,
};
use bevy::prelude::Resource;
use hexx::Hex;
use rand::rngs::ChaCha8Rng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

/// The seed used for all random generation.
///
/// The same seed always leads to the same numbers, no matter which machine or which version of our dependencies we are using.
#[derive(Resource, Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct UniverseSeed {
    seed: u64,
}

/// Everything in here gets its own random numbers, so when something needs more of them it doesn't change all the others.
///
/// The values are part of what leads to these numbers. Changing them would change all existing seeds.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RandomNumbersFor {
    AsteroidPositions = 0,
    AsteroidProperties = 1,
    /// Which sectors of a cluster are connected with the ones right next to them, even though that isn't required.
    Gates = 2,
    /// Where these gates are.
    GatePositions = 3,
    /// What kind of sector it is, and everything inside except for the asteroids themselves.
    SectorFeatures = 4,
    /// Where a cluster is, and which sectors belong to it. All clusters have coordinates of their own.
    Clusters = 6,
    /// The same as [Self::Gates], but for the ways from one cluster to another.
    GatesBetweenClusters = 7,
    /// Whether there's an asteroid belt around a star, on which orbit, and what it consists of.
    AsteroidBelts = 8,
    /// What can be mined on the planets around a star.
    PlanetOres = 9,
    /// Which cluster gets which name. It's the same for the entire map.
    ClusterNames = 10,
    /// What's left of a ship after it has been destroyed.
    Wrecks = 11,
    /// Which building of a colony is hit by a bombardment.
    Bombardments = 12,
    /// Which asteroids turn into something else because of an [upgrade](game_data::UpgradeEffect::TransmuteAsteroids).
    Transmutation = 13,
    /// Which ships come out of an [EvilGate](crate::components::EvilGate), and where they wait.
    EvilShips = 14,
}

impl UniverseSeed {
    pub const fn from_seed(seed: u64) -> Self {
        Self { seed }
    }

    pub fn for_sector(&self, coordinates: Hex, purpose: RandomNumbersFor) -> ChaCha8Rng {
        let [x, y] = [coordinates.x, coordinates.y].map(i32::to_le_bytes);
        self.create_rng(x, y, purpose)
    }

    /// Ids are never used twice, so every ship gets its own numbers.
    pub fn for_ship(&self, ship: PersistentShipId, purpose: RandomNumbersFor) -> ChaCha8Rng {
        self.create_rng(ship.as_u32().to_le_bytes(), [0; 4], purpose)
    }

    /// Whether something happens to an asteroid, with a chance in percent. Asteroids get a new id whenever they come back, so the
    /// next time might be different.
    pub fn happens_to_asteroid(
        &self,
        asteroid: PersistentAsteroidId,
        percent: u32,
        purpose: RandomNumbersFor,
    ) -> bool {
        let mut rng = self.create_rng(asteroid.as_u32().to_le_bytes(), [2; 4], purpose);
        rng.random_range(0..100) < percent
    }

    /// Uses other numbers than a ship with the same id.
    pub fn for_station(
        &self,
        station: PersistentStationId,
        purpose: RandomNumbersFor,
    ) -> ChaCha8Rng {
        self.create_rng(station.as_u32().to_le_bytes(), [1; 4], purpose)
    }

    /// Every time a colony loses a building, there are new numbers for the next one.
    pub fn for_colony(
        &self,
        colony: PersistentStationId,
        buildings: u32,
        purpose: RandomNumbersFor,
    ) -> ChaCha8Rng {
        let colony = colony.as_u32().to_le_bytes();
        self.create_rng(colony, buildings.to_le_bytes(), purpose)
    }

    fn create_rng(&self, x: [u8; 4], y: [u8; 4], purpose: RandomNumbersFor) -> ChaCha8Rng {
        // Hashes would be shorter, but they are free to change with every update.
        let mut seed = [0; 32];
        seed[0..8].copy_from_slice(&self.seed.to_le_bytes());
        seed[8..12].copy_from_slice(&x);
        seed[12..16].copy_from_slice(&y);

        let mut rng = ChaCha8Rng::from_seed(seed);
        rng.set_stream(purpose as u64);
        rng
    }
}

impl Display for UniverseSeed {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.seed)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use RandomNumbersFor::{AsteroidPositions, AsteroidProperties};
    use rand::Rng;
    use rstest::rstest;

    /// Any change in here means that all existing seeds lead to another universe.
    #[rstest]
    #[case::positions(42, Hex::new(1, -2), AsteroidPositions, 16_082_976_681_982_040_770)]
    #[case::properties(42, Hex::new(1, -2), AsteroidProperties, 4_449_949_741_032_095_088)]
    #[case::other_sector(42, Hex::new(-2, 1), AsteroidPositions, 15_307_184_440_654_287_187)]
    #[case::other_seed(43, Hex::new(1, -2), AsteroidPositions, 4_047_036_573_109_650_333)]
    fn seeds_always_lead_to_the_same_numbers(
        #[case] seed: u64,
        #[case] sector: Hex,
        #[case] purpose: RandomNumbersFor,
        #[case] expected: u64,
    ) {
        let mut rng = UniverseSeed::from_seed(seed).for_sector(sector, purpose);
        assert_eq!(expected, rng.next_u64());
    }
}
