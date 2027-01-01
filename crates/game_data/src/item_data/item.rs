use crate::PriceRange;
use crate::color::{color_from_hex, white};
use crate::manifest::ManifestEntry;
use bevy::color::Color;
use serde::Deserialize;
use std::path::PathBuf;

/// Holds all relevant data for one specific item.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemData {
    /// User-Facing Name for this item
    /// TODO: Should be determined through i18n and not stored here to allow language switching without restarts (?).
    pub name: String,

    /// The path of the image inside the assets folder.
    pub icon: PathBuf,

    /// Its icon is tinted with that, and so are the asteroids it comes from. Everything that doesn't need to be recognized
    /// from far away can stay white.
    #[serde(default = "white", deserialize_with = "color_from_hex")]
    pub color: Color,

    /// Min-Max [PriceRange] for this item.
    pub price: PriceRange,

    /// How much space a single instance of this item uses. A bigger size means less items will fit into a ship.
    pub size: u32,

    /// Whether there are gas giants made of this. That's where ships get it from, instead of asteroids or stations.
    #[serde(default)]
    pub is_gas: bool,

    /// How many gas giants there are with this, as a percentage of what's normal.
    #[serde(default = "normal_frequency")]
    pub gas_frequency: u32,

    /// Raw material that's mined on asteroids or planets. Fits into ore bays.
    #[serde(default)]
    pub is_ore: bool,
}

fn normal_frequency() -> u32 {
    100
}

impl ManifestEntry for ItemData {
    const DIRECTORY: &'static str = "items";
}
