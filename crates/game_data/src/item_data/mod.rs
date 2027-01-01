mod item;

use crate::{Id, Manifest, create_id_constants};
pub use item::ItemData;

pub type ItemId = Id<ItemData>;

/// Contains all parsed item data.
pub type ItemManifest = Manifest<ItemData>;

create_id_constants!(
    ItemId,
    REFINED_METALS_ITEM,
    SILICA_ITEM,
    WAFER_ITEM,
    IRON_ORE_ITEM,
    CRYSTAL_ORE_ITEM,
    COPPER_ORE_ITEM,
    HYDROGEN_ITEM,
    METHANE_ITEM,
    HELIUM_ITEM,
    ENERGY_CELL_ITEM,
    MEAL_ITEM,
    TOOL_ITEM,
    LAB_SUPPLIES_ITEM,
    GADGET_ITEM,
    AMMUNITION_ITEM
);
