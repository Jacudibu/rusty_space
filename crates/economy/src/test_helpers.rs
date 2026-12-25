//! A bunch of items which are only used within tests.

use game_data::{ItemData, ItemId, ItemManifest, PriceRange, create_id_constants};
use rstest::fixture;

create_id_constants!(ItemId, ITEM_WITH_SIZE_1);
create_id_constants!(ItemId, ITEM_WITH_SIZE_2);
create_id_constants!(ItemId, ITEM_WITH_SIZE_25);
create_id_constants!(ItemId, ITEM_WITH_SIZE_26);

fn create_item(name: &str, size: u32) -> ItemData {
    ItemData {
        id: ItemId::from_name(name),
        name: name.into(),
        icon: Default::default(),
        price: PriceRange::new(10, 20),
        size,
    }
}

#[fixture]
#[once]
pub fn item_manifest() -> ItemManifest {
    ItemManifest::new([
        create_item(ITEM_WITH_SIZE_1_NAME, 1),
        create_item(ITEM_WITH_SIZE_2_NAME, 2),
        create_item(ITEM_WITH_SIZE_25_NAME, 25),
        create_item(ITEM_WITH_SIZE_26_NAME, 26),
    ])
    .unwrap()
}
