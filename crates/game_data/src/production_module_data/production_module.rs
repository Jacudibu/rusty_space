use crate::manifest::ManifestEntry;
use crate::serde_ids::{id_from_name, ids_from_names};
use crate::{Constructable, ConstructableSiteData, ItemId, RecipeId, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of a single Production Line
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    /// What the workers in here need to do their job, on top of what every worker wants.
    #[serde(deserialize_with = "id_from_name")]
    pub utilities: ItemId,
    /// List of things that can be produced
    #[serde(deserialize_with = "ids_from_names")]
    pub available_recipes: Vec<RecipeId>,
    /// Solar panels aren't of much use without any sunlight. Everything else can be built anywhere.
    #[serde(default)]
    pub requires_star: bool,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl ManifestEntry for ProductionModuleData {
    const DIRECTORY: &'static str = "production_modules";
}

impl Constructable for ProductionModuleData {
    fn name(&self) -> &str {
        &self.name
    }

    fn tier(&self) -> Option<Tier> {
        Some(self.tier)
    }

    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
