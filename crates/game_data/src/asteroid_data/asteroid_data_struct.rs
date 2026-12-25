use crate::ItemId;
use bevy::color::Color;
use std::ops::Range;
use std::path::PathBuf;

/// Mainly used during universe generation to spawn asteroids.
pub struct AsteroidData {
    pub name: String,
    pub material: ItemId,
    pub amount: Range<u32>,
    /// The path of the image inside the assets folder.
    pub sprite: PathBuf,
    pub sprite_color: Color,
}
