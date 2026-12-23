use crate::game_data::generic_manifest_without_raw_data::DataCanBeUsedAsRawData;
use crate::game_data::production_module_data::ProductionModuleId;
use crate::game_data::serde_ids::{id_from_name, ids_from_names};
use crate::game_data::{Constructable, ConstructableSiteData, RecipeId};
use bevy::prelude::TypePath;
use leafwing_manifest::identifier::Id;
use serde::Deserialize;

/// Defines the costs and capabilities of a single Production Line
#[derive(TypePath, Deserialize)]
pub struct ProductionModuleData {
    /// Unique ID to differentiate between recipes
    #[serde(deserialize_with = "id_from_name")]
    pub id: ProductionModuleId,
    /// User Facing name thingy
    pub name: String,
    /// List of things that can be produced
    #[serde(deserialize_with = "ids_from_names")]
    pub available_recipes: Vec<RecipeId>,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl DataCanBeUsedAsRawData for ProductionModuleData {
    const FILE_NAME: &'static str = "production_modules.ron";

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Constructable for ProductionModuleData {
    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
