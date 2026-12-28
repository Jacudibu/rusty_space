use bevy::prelude::Resource;
use game_data::ItemId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What players have decided about their map. Together with the [UniverseSeed](super::universe_seed::UniverseSeed),
/// this determines everything that's behind the gates nobody has opened yet.
///
/// None of it ever changes once the game has started.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct MapSettings {
    pub sectors: SectorShares,
    /// The chance for a gate between two neighbors that would also be connected without it.
    /// Without any of these, the map only has branches. The more there are, the more loops it has.
    pub circular_connections: CircularConnections,
    /// How many goods it takes to open a gate.
    pub gate_cost: Percentage,
    /// Whatever is missing in here uses the default, so nobody has to know which ores there are.
    pub ores: BTreeMap<ItemId, OreSettings>,
}

impl MapSettings {
    pub fn ore(&self, ore: ItemId) -> OreSettings {
        self.ores.get(&ore).copied().unwrap_or_default()
    }
}

/// How often every kind of sector shows up, compared to the other ones. They don't have to add up to anything.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct SectorShares {
    pub asteroid_fields: u32,
    pub star_systems: u32,
    pub empty: u32,
}

impl Default for SectorShares {
    fn default() -> Self {
        Self {
            asteroid_fields: 45,
            star_systems: 40,
            empty: 15,
        }
    }
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct CircularConnections(pub Percentage);

impl Default for CircularConnections {
    fn default() -> Self {
        Self(Percentage(10))
    }
}

impl CircularConnections {
    /// Goes from 0.0 to 1.0.
    pub fn chance(&self) -> f64 {
        f64::from(self.0.0.min(100)) / 100.0
    }
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct OreSettings {
    /// How likely it is to find a field with this ore, compared to all the other ores.
    pub frequency: Percentage,
    /// How many asteroids there are in every field.
    pub density: Percentage,
    /// How much every asteroid contains.
    pub richness: Percentage,
}

/// Compared to what's normal, so nothing changes with 100 %.
///
/// These are whole numbers, because every machine has to end up with the same result.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(transparent)]
pub struct Percentage(pub u32);

impl Default for Percentage {
    fn default() -> Self {
        Self(100)
    }
}

impl Percentage {
    pub fn of(&self, amount: u32) -> u32 {
        let result = u64::from(amount) * u64::from(self.0) / 100;
        result.try_into().unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::nothing(0, 500, 0)]
    #[case::less(25, 50, 12)]
    #[case::the_same(100, 499, 499)]
    #[case::more(250, 3, 7)]
    #[case::too_much(200, u32::MAX, u32::MAX)]
    fn percentages(#[case] percentage: u32, #[case] amount: u32, #[case] expected: u32) {
        assert_eq!(expected, Percentage(percentage).of(amount));
    }
}
