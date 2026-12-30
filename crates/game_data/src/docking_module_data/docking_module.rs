use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a module which allows more ships to dock at a station.
#[derive(Deserialize)]
pub struct DockingModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    /// How many additional ships may be docked at once.
    pub ship_capacity: u32,
    /// How many additional ships may dock or undock at the same time.
    pub simultaneous_interactions: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl ManifestEntry for DockingModuleData {
    const DIRECTORY: &'static str = "docking_modules";
}

impl Constructable for DockingModuleData {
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
