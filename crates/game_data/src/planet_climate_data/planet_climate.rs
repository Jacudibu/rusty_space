use crate::ItemId;
use crate::manifest::ManifestEntry;
use crate::serde_ids::ids_from_names;
use serde::Deserialize;

/// Everything that's true for all planets which are equally warm.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanetClimateData {
    /// All of them can be found on every single one of these planets.
    #[serde(deserialize_with = "ids_from_names")]
    pub guaranteed_ores: Vec<ItemId>,
    /// Which ones there are is random. All of them are equally likely.
    #[serde(deserialize_with = "ids_from_names")]
    pub possible_ores: Vec<ItemId>,
}

impl PlanetClimateData {
    pub fn ores(&self) -> impl Iterator<Item = &ItemId> {
        self.guaranteed_ores.iter().chain(&self.possible_ores)
    }
}

impl ManifestEntry for PlanetClimateData {
    const DIRECTORY: &'static str = "planet_climates";
}
