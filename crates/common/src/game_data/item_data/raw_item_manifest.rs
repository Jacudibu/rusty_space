use crate::game_data::item_data::raw_item::RawItemData;
use bevy::asset::Asset;
use bevy::prelude::TypePath;
use serde::Deserialize;

/// The content of items.ron.
#[derive(Asset, TypePath, Deserialize)]
#[serde(transparent)]
pub struct RawItemManifest {
    pub items: Vec<RawItemData>,
}
