mod recipe;

use crate::{Id, Manifest, create_id_constants};
pub use recipe::{RecipeData, RecipeElement};

pub type RecipeId = Id<RecipeData>;

/// Contains all parsed crafting recipes.
pub type RecipeManifest = Manifest<RecipeData>;

create_id_constants!(
    RecipeId,
    SILICA_RECIPE_T0,
    REFINED_METALS_RECIPE_T0,
    WAFERS_RECIPE_T0,
    SOLAR_ENERGY_RECIPE_T0,
    ENERGY_CELLS_RECIPE_SPACEPORT
);
