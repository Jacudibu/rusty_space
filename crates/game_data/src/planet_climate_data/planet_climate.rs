use crate::manifest::ManifestEntry;
use crate::serde_ids::{id_from_name, ids_from_names};
use crate::{ItemId, RecipeElement};
use serde::Deserialize;

/// Everything that's true for all planets which are equally warm.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanetClimateData {
    /// Every building needs these on top of its own materials, except for spaceports.
    pub additional_materials: Vec<RecipeElement>,
    /// All of them can be found on every single one of these planets.
    #[serde(deserialize_with = "ids_from_names")]
    pub guaranteed_ores: Vec<ItemId>,
    /// Which ones there are is random. All of them are equally likely.
    #[serde(deserialize_with = "ids_from_names")]
    pub possible_ores: Vec<ItemId>,
    /// How fast mines are, in percent.
    pub mining_speed: u32,
    /// Some ores are easier or harder to get than the others.
    pub mining_speed_overrides: Vec<MiningSpeedOverride>,
}

/// Replaces the speed for all the other ores.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MiningSpeedOverride {
    #[serde(deserialize_with = "id_from_name")]
    pub ore: ItemId,
    /// In percent.
    pub speed: u32,
}

impl PlanetClimateData {
    pub fn ores(&self) -> impl Iterator<Item = &ItemId> {
        self.guaranteed_ores.iter().chain(&self.possible_ores)
    }

    /// How fast mines for this ore are, in percent.
    pub fn mining_speed_for(&self, ore: &ItemId) -> u32 {
        let mut overrides = self.mining_speed_overrides.iter();
        let speed = overrides.find(|x| x.ore == *ore).map(|x| x.speed);
        speed.unwrap_or(self.mining_speed)
    }
}

impl ManifestEntry for PlanetClimateData {
    const DIRECTORY: &'static str = "planet_climates";
}
