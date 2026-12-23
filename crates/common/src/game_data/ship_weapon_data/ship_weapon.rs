use crate::game_data::generic_manifest_without_raw_data::DataCanBeUsedAsRawData;
use crate::game_data::serde_ids::id_from_name;
use crate::game_data::{RecipeElement, ShipWeaponId};
use bevy::prelude::TypePath;
use leafwing_manifest::identifier::Id;
use serde::Deserialize;

#[derive(TypePath, Deserialize)]
pub struct ShipWeaponData {
    /// Unique ID to differentiate between weapons
    #[serde(deserialize_with = "id_from_name")]
    pub id: ShipWeaponId,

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

impl DataCanBeUsedAsRawData for ShipWeaponData {
    const FILE_NAME: &'static str = "ship_weapons.ron";

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        format!("{:?}", self.id)
    }
}
