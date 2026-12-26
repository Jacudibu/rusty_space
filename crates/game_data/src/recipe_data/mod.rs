mod recipe;

use crate::{Id, Manifest, create_id_constants};
pub use recipe::{RecipeData, RecipeElement};

pub type RecipeId = Id<RecipeData>;

/// Contains all parsed crafting recipes.
pub type RecipeManifest = Manifest<RecipeData>;

create_id_constants!(
    RecipeId,
    SILICA_RECIPE,
    REFINED_METALS_RECIPE,
    WAFERS_RECIPE,
    SOLAR_ENERGY_RECIPE
);
