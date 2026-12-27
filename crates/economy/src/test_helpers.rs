//! A bunch of items which are only used within tests.

use game_data::{ItemData, ItemId, ItemManifest, PriceRange, create_id_constants};
use rstest::fixture;

create_id_constants!(ItemId, ITEM_WITH_SIZE_1);
create_id_constants!(ItemId, ITEM_WITH_SIZE_2);
create_id_constants!(ItemId, ITEM_WITH_SIZE_25);
create_id_constants!(ItemId, ITEM_WITH_SIZE_26);

fn create_item(name: &str, size: u32) -> ItemData {
    ItemData {
        name: name.into(),
        icon: Default::default(),
        color: Default::default(),
        price: PriceRange::new(10, 20),
        size,
        is_gas: false,
    }
}

#[fixture]
#[once]
pub fn item_manifest() -> ItemManifest {
    [
        (ITEM_WITH_SIZE_1_NAME, 1),
        (ITEM_WITH_SIZE_2_NAME, 2),
        (ITEM_WITH_SIZE_25_NAME, 25),
        (ITEM_WITH_SIZE_26_NAME, 26),
    ]
    .into_iter()
    .map(|(name, size)| (ItemId::from_name(name), create_item(name, size)))
    .collect()
}
