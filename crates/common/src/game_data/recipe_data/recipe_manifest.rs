use crate::game_data::RecipeData;
use crate::game_data::generic_manifest_without_raw_data::GenericManifestWithoutRawData;

/// Contains all parsed crafting recipes.
pub type RecipeManifest = GenericManifestWithoutRawData<RecipeData>;
