use crate::generic_manifest_without_raw_data::DataCanBeUsedAsRawData;
use crate::serde_ids::id_from_name;
use crate::{Constructable, ConstructableSiteData, StorageModuleId};
use bevy::prelude::TypePath;
use leafwing_manifest::identifier::Id;
use serde::Deserialize;

/// Defines the costs and capabilities of a module which increases the storage space of a station.
#[derive(TypePath, Deserialize)]
pub struct StorageModuleData {
    /// Unique ID to differentiate between modules
    #[serde(deserialize_with = "id_from_name")]
    pub id: StorageModuleId,
    /// User Facing name thingy
    pub name: String,
    /// The additional storage space provided by this module.
    pub capacity: u32,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl DataCanBeUsedAsRawData for StorageModuleData {
    const FILE_NAME: &'static str = "storage_modules.ron";

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Constructable for StorageModuleData {
    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
