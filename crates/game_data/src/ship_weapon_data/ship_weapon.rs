use crate::RecipeElement;
use crate::manifest::ManifestEntry;
use serde::Deserialize;

/// Most of the fields are optional, so typos would go unnoticed if we didn't deny unknown ones.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipWeaponData {
    /// What it's called inside the game.
    pub name: String,

    pub energy_cost: u16,
    pub cpu_cost: u16,

    /// How much build power this... 'weapon' provides, if any.
    #[serde(default)]
    pub build_power: Option<u32>,

    /// How much ore per second this weapon can mine, if any.
    #[serde(default)]
    pub asteroid_mining_strength: Option<u32>,

    /// How much gas per second this weapon can harvest, if any.
    #[serde(default)]
    pub gas_harvesting_strength: Option<u32>,

    /// Bill of materials required to build this.
    pub required_materials: Vec<RecipeElement>,
}

impl ManifestEntry for ShipWeaponData {
    const DIRECTORY: &'static str = "ship_weapons";
}
