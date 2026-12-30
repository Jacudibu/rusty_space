use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use crate::{Constructable, ConstructableSiteData, ItemId, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a single ship production line
#[derive(Deserialize)]
pub struct ShipyardModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    /// What the workers in here need to do their job, on top of what every worker wants.
    #[serde(deserialize_with = "id_from_name")]
    pub utilities: ItemId,
    /// How fast it builds ships, in percent. With 200, they only need half of their usual time.
    pub build_speed: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
    // TODO: Settings to only allow certain ship types should be defined here.
}

impl ManifestEntry for ShipyardModuleData {
    const DIRECTORY: &'static str = "shipyard_modules";
}

impl Constructable for ShipyardModuleData {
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
