use crate::ItemId;
use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use serde::Deserialize;
use std::ops::Range;
use std::path::PathBuf;

/// Mainly used during universe generation to spawn asteroids.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AsteroidData {
    /// User-facing name
    pub name: String,
    /// The ore inside of it, which also decides about the [color](crate::ItemData::color) of the asteroid.
    #[serde(deserialize_with = "id_from_name")]
    pub material: ItemId,
    pub amount: Range<u32>,
    /// How many fields there are with these asteroids, as a percentage of what's normal. Players can still
    /// change that for their own map, this is what they start with.
    #[serde(default = "normal_frequency")]
    pub frequency: u32,
    /// The path of the image inside the assets folder.
    pub sprite: PathBuf,
}

fn normal_frequency() -> u32 {
    100
}

impl ManifestEntry for AsteroidData {
    const DIRECTORY: &'static str = "asteroids";
}
