use crate::game_data::generic_manifest::GenericManifest;
use crate::game_data::item_data::raw_item::RawItemData;
use crate::game_data::item_data::raw_item_manifest::RawItemManifest;
use crate::game_data::loading::{DuplicateIdError, ManifestFile, collect_unique};
use crate::game_data::{ItemData, ItemId};
use crate::types::price_range::PriceRange;
use bevy::asset::AssetServer;
use bevy::prelude::World;
use leafwing_manifest::identifier::Id;
use leafwing_manifest::manifest::{Manifest, ManifestFormat};

/// Contains all parsed item data, which will never change during gameplay.
pub type ItemManifest = GenericManifest<ItemData>;

impl ManifestFile for ItemManifest {
    const FILE_NAME: &'static str = "items.ron";
}

impl Manifest for ItemManifest {
    type RawManifest = RawItemManifest;
    type RawItem = RawItemData;
    type Item = ItemData;
    type ConversionError = DuplicateIdError;
    const FORMAT: ManifestFormat = ManifestFormat::Custom;

    fn from_raw_manifest(
        raw_manifest: Self::RawManifest,
        world: &mut World,
    ) -> Result<Self, Self::ConversionError> {
        let asset_server = world.resource::<AssetServer>();

        let entries = raw_manifest.items.into_iter().map(|raw_item| {
            let id = ItemId::from_name(&raw_item.name);

            let item = ItemData {
                id,
                name: raw_item.name,
                price: PriceRange::new(raw_item.price_min, raw_item.price_max),
                icon: asset_server.load(raw_item.icon),
                size: raw_item.size,
            };

            (id, item.name.clone(), item)
        });

        Ok(Self::from(collect_unique(entries)?))
    }

    #[inline]
    fn get(&self, id: Id<Self::Item>) -> Option<&Self::Item> {
        self.get_by_ref(&id)
    }
}
