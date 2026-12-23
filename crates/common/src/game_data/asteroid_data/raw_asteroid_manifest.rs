use crate::game_data::asteroid_data::raw_asteroid_data::RawAsteroidData;
use bevy::asset::Asset;
use bevy::prelude::TypePath;
use serde::Deserialize;

/// The content of asteroids.ron.
#[derive(Asset, TypePath, Deserialize)]
#[serde(transparent)]
pub struct RawAsteroidManifest {
    pub raw_data: Vec<RawAsteroidData>,
}
