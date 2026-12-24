use crate::ItemId;
use crate::Milliseconds;
use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use serde::Deserialize;

/// Defines a single production step.
#[derive(Deserialize)]
#[allow(dead_code)]
pub struct RecipeData {
    /// Useful to differentiate if an item has multiple recipes
    pub name: String,
    /// How long it will take to process this recipe once, in milliseconds
    pub duration: Milliseconds,
    /// The required ingredients to get production starting
    pub input: Vec<RecipeElement>,
    /// Yields of a single production run
    pub output: Vec<RecipeElement>,
}

impl ManifestEntry for RecipeData {
    const DIRECTORY: &'static str = "recipes";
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
