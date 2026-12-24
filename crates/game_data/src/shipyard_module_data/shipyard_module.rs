use crate::Id;
use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use crate::{Constructable, ConstructableSiteData, ShipyardModuleId};
use serde::Deserialize;

/// Defines the costs and capabilities of a single ship production line
#[derive(Deserialize)]
pub struct ShipyardModuleData {
    /// Unique ID to differentiate between recipes
    #[serde(deserialize_with = "id_from_name")]
    pub id: ShipyardModuleId,
    /// User Facing name thingy
    pub name: String,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
    // TODO: Settings to only allow certain ship types should be defined here, maybe with build speed modifiers.
}

impl ManifestEntry for ShipyardModuleData {
    const FILE_NAME: &'static str = "shipyard_modules.ron";
    type Raw = Self;

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Constructable for ShipyardModuleData {
    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
