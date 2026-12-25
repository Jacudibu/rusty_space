use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData};
use serde::Deserialize;

/// Defines the costs and capabilities of a single ship production line
#[derive(Deserialize)]
pub struct ShipyardModuleData {
    /// User Facing name thingy
    pub name: String,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
    // TODO: Settings to only allow certain ship types should be defined here, maybe with build speed modifiers.
}

impl ManifestEntry for ShipyardModuleData {
    const DIRECTORY: &'static str = "shipyard_modules";
}

impl Constructable for ShipyardModuleData {
    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
