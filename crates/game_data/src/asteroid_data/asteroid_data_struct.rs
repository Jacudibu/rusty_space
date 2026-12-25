use crate::asteroid_data::raw_asteroid_data::RawAsteroidData;
use crate::manifest::ManifestEntry;
use crate::{Id, ItemId};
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

impl ManifestEntry for AsteroidData {
    const FILE_NAME: &'static str = "asteroids.ron";
    type Raw = RawAsteroidData;

    fn id(&self) -> Id<Self> {
        Id::from_name(&self.name)
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl From<RawAsteroidData> for AsteroidData {
    fn from(raw: RawAsteroidData) -> Self {
        Self {
            name: raw.name,
            material: raw.material,
            amount: raw.amount_min..raw.amount_max,
            sprite: raw.sprite,
            sprite_color: raw.sprite_color,
        }
    }
}
