use crate::generic_manifest_without_raw_data::DataCanBeUsedAsRawData;
use crate::serde_ids::id_from_name;
use crate::{Constructable, ConstructableSiteData, DockingModuleId};
use bevy::prelude::TypePath;
use leafwing_manifest::identifier::Id;
use serde::Deserialize;

/// Defines the costs and capabilities of a module which allows more ships to dock at a station.
#[derive(TypePath, Deserialize)]
pub struct DockingModuleData {
    /// Unique ID to differentiate between modules
    #[serde(deserialize_with = "id_from_name")]
    pub id: DockingModuleId,
    /// User Facing name thingy
    pub name: String,
    /// How many additional ships may be docked at once.
    pub ship_capacity: u32,
    /// How many additional ships may dock or undock at the same time.
    pub simultaneous_interactions: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl DataCanBeUsedAsRawData for DockingModuleData {
    const FILE_NAME: &'static str = "docking_modules.ron";

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Constructable for DockingModuleData {
    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
