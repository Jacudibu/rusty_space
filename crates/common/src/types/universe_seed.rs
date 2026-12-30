use bevy::prelude::Resource;
use hexx::Hex;
use rand::SeedableRng;
use rand::rngs::ChaCha8Rng;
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
    /// Where players start, and the surroundings of that sector.
    Start = 5,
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
}

impl UniverseSeed {
    pub const fn from_seed(seed: u64) -> Self {
        Self { seed }
    }

    pub fn for_sector(&self, coordinates: Hex, purpose: RandomNumbersFor) -> ChaCha8Rng {
        // Hashes would be shorter, but they are free to change with every update.
        let mut seed = [0; 32];
        seed[0..8].copy_from_slice(&self.seed.to_le_bytes());
        seed[8..12].copy_from_slice(&coordinates.x.to_le_bytes());
        seed[12..16].copy_from_slice(&coordinates.y.to_le_bytes());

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
