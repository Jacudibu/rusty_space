use crate::PriceRange;
use crate::manifest::ManifestEntry;
use serde::Deserialize;
use std::path::PathBuf;

/// Holds all relevant data for one specific item.
#[derive(Deserialize)]
pub struct ItemData {
    /// User-Facing Name for this item
    /// TODO: Should be determined through i18n and not stored here to allow language switching without restarts (?).
    pub name: String,

    /// The path of the image inside the assets folder.
    pub icon: PathBuf,

    /// Min-Max [PriceRange] for this item.
    pub price: PriceRange,

    /// How much space a single instance of this item uses. A bigger size means less items will fit into a ship.
    pub size: u32,

    /// Whether there are gas giants made of this. That's where ships get it from, instead of asteroids or stations.
    #[serde(default)]
    pub is_gas: bool,
}

impl ManifestEntry for ItemData {
    const DIRECTORY: &'static str = "items";
}
