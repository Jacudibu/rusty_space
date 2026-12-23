use crate::game_data::ship_hull_data::raw_ship_hull::RawShipHullData;
use bevy::asset::Asset;
use bevy::prelude::TypePath;
use serde::Deserialize;

/// The content of ship_hulls.ron.
#[derive(Asset, TypePath, Deserialize)]
#[serde(transparent)]
pub struct RawShipHullManifest {
    pub raw_data: Vec<RawShipHullData>,
}
