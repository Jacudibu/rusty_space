//! A bunch of items which are only used within tests.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::prelude::{AssetApp, AssetPlugin, Image};
use game_data::{ItemId, ItemManifest, RawItemData, RawItemManifest, create_id_constants};
use leafwing_manifest::manifest::Manifest;
use rstest::fixture;

create_id_constants!(ItemId, ITEM_WITH_SIZE_1);
create_id_constants!(ItemId, ITEM_WITH_SIZE_2);
create_id_constants!(ItemId, ITEM_WITH_SIZE_25);
create_id_constants!(ItemId, ITEM_WITH_SIZE_26);

fn create_item(name: &str, size: u32) -> RawItemData {
    RawItemData {
        name: name.into(),
        icon: Default::default(),
        price_min: 10,
        price_max: 20,
        size,
    }
}

#[fixture]
#[once]
pub fn item_manifest() -> ItemManifest {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(AssetPlugin::default());
    app.init_asset::<Image>();

    let world = app.world_mut();
    ItemManifest::from_raw_manifest(
        RawItemManifest {
            items: vec![
                create_item(ITEM_WITH_SIZE_1_NAME, 1),
                create_item(ITEM_WITH_SIZE_2_NAME, 2),
                create_item(ITEM_WITH_SIZE_25_NAME, 25),
                create_item(ITEM_WITH_SIZE_26_NAME, 26),
            ],
        },
        world,
    )
    .unwrap()
}
