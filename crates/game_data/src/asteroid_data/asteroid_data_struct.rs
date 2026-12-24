use crate::ItemId;
use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use bevy::color::Color;
use serde::Deserialize;
use std::ops::Range;
use std::path::PathBuf;

/// Mainly used during universe generation to spawn asteroids.
#[derive(Deserialize)]
pub struct AsteroidData {
    /// User-facing name
    pub name: String,
    #[serde(deserialize_with = "id_from_name")]
    pub material: ItemId,
    pub amount: Range<u32>,
    /// The path of the image inside the assets folder.
    pub sprite: PathBuf,
    pub sprite_color: Color,
}

impl ManifestEntry for AsteroidData {
    const DIRECTORY: &'static str = "asteroids";
}
