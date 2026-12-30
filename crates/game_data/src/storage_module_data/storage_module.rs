use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a module which increases the storage space of a station.
#[derive(Deserialize)]
pub struct StorageModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    /// The additional storage space provided by this module.
    pub capacity: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl ManifestEntry for StorageModuleData {
    const DIRECTORY: &'static str = "storage_modules";
}

impl Constructable for StorageModuleData {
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
