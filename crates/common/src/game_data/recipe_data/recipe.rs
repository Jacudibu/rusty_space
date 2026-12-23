use crate::game_data::ItemId;
use crate::game_data::generic_manifest_without_raw_data::DataCanBeUsedAsRawData;
use crate::game_data::recipe_data::RecipeId;
use crate::game_data::serde_ids::id_from_name;
use crate::simulation_time::Milliseconds;
use bevy::prelude::TypePath;
use leafwing_manifest::identifier::Id;
use serde::Deserialize;

/// Defines a single production step.
#[derive(TypePath, Deserialize)]
#[allow(dead_code)]
pub struct RecipeData {
    /// Unique ID to differentiate between recipes
    #[serde(deserialize_with = "id_from_name")]
    pub id: RecipeId,
    /// Useful to differentiate if an item has multiple recipes
    pub name: String,
    /// How long it will take to process this recipe once, in milliseconds
    pub duration: Milliseconds,
    /// The required ingredients to get production starting
    pub input: Vec<RecipeElement>,
    /// Yields of a single production run
    pub output: Vec<RecipeElement>,
}

impl DataCanBeUsedAsRawData for RecipeData {
    const FILE_NAME: &'static str = "recipes.ron";

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

/// Defines an item with a given quantity.
#[derive(Deserialize, Copy, Clone)]
pub struct RecipeElement {
    /// The item represented by this object
    #[serde(rename = "item", deserialize_with = "id_from_name")]
    pub item_id: ItemId,
    /// The quantity of the assigned item.
    pub amount: u32,
}
