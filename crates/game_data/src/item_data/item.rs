use crate::ItemId;
use crate::PriceRange;
use std::path::PathBuf;

/// Holds all relevant data for one specific item.
pub struct ItemData {
    pub id: ItemId,

    /// User-Facing Name for this item
    /// TODO: Should be determined through i18n and not stored here to allow language switching without restarts (?).
    pub name: String,

    /// The path of the image inside the assets folder.
    pub icon: PathBuf,

    /// Min-Max [PriceRange] for this item.
    pub price: PriceRange,

    /// How much space a single instance of this item uses. A bigger size means less items will fit into a ship.
    pub size: u32,
}
