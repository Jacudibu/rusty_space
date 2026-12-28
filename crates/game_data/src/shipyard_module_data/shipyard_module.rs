use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a single ship production line
#[derive(Deserialize)]
pub struct ShipyardModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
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

    fn tier(&self) -> Tier {
        self.tier
    }

    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
