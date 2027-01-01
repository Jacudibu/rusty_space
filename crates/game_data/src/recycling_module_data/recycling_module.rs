use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Milliseconds, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a module which takes wrecks apart.
///
/// That happens in many small steps, each of which needs some energy and recovers a few items.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecyclingModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    /// How long a single step takes.
    pub duration: Milliseconds,
    /// How much a single step uses up.
    pub energy_cells: u32,
    /// How much a single step recovers.
    pub items: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl RecyclingModuleData {
    /// As long as there are enough wrecks.
    pub fn items_per_minute(&self) -> f32 {
        self.items as f32 * 60_000.0 / self.duration as f32
    }
}

impl ManifestEntry for RecyclingModuleData {
    const DIRECTORY: &'static str = "recycling_modules";
}

impl Constructable for RecyclingModuleData {
    fn name(&self) -> &str {
        &self.name
    }

    fn tier(&self) -> Option<Tier> {
        Some(self.tier)
    }

    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
