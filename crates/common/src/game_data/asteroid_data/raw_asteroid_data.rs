use crate::game_data::ItemId;
use crate::game_data::serde_ids::id_from_name;
use bevy::color::Color;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
pub struct RawAsteroidData {
    pub name: String,
    #[serde(deserialize_with = "id_from_name")]
    pub material: ItemId,
    pub amount_min: u32,
    pub amount_max: u32,
    pub sprite: PathBuf,
    pub sprite_color: Color,
}
