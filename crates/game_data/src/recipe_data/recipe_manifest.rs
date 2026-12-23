use crate::RecipeData;
use crate::generic_manifest_without_raw_data::GenericManifestWithoutRawData;

/// Contains all parsed crafting recipes.
pub type RecipeManifest = GenericManifestWithoutRawData<RecipeData>;
