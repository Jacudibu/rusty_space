use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Tier, TurretSet};
use serde::Deserialize;

/// Defines the costs and capabilities of a module which allows a station to defend itself.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefenseModuleData {
    /// User Facing name thingy
    pub name: String,
    pub tier: Tier,
    pub turrets: TurretSet,
    /// Stuff required to construct this module.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

impl ManifestEntry for DefenseModuleData {
    const DIRECTORY: &'static str = "defense_modules";
}

impl Constructable for DefenseModuleData {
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
