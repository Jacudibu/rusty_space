use crate::item_data::raw_item::RawItemData;
use crate::manifest::ManifestEntry;
use crate::{Id, ItemId, PriceRange};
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

impl ManifestEntry for ItemData {
    const FILE_NAME: &'static str = "items.ron";
    type Raw = RawItemData;

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl From<RawItemData> for ItemData {
    fn from(raw: RawItemData) -> Self {
        Self {
            id: ItemId::from_name(&raw.name),
            name: raw.name,
            icon: raw.icon,
            price: PriceRange::new(raw.price_min, raw.price_max),
            size: raw.size,
        }
    }
}
