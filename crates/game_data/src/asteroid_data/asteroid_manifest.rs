use crate::asteroid_data::AsteroidDataId;
use crate::asteroid_data::asteroid_data_struct::AsteroidData;
use crate::asteroid_data::raw_asteroid_data::RawAsteroidData;
use crate::asteroid_data::raw_asteroid_manifest::RawAsteroidManifest;
use crate::generic_manifest::GenericManifest;
use crate::loading::{DuplicateIdError, ManifestFile, collect_unique};
use bevy::prelude::World;
use leafwing_manifest::identifier::Id;
use leafwing_manifest::manifest::{Manifest, ManifestFormat};

/// Contains the parsed definitions and spawn instructions for all kinds of asteroids.
pub type AsteroidManifest = GenericManifest<AsteroidData>;

impl ManifestFile for AsteroidManifest {
    const FILE_NAME: &'static str = "asteroids.ron";
}

impl Manifest for AsteroidManifest {
    type RawManifest = RawAsteroidManifest;
    type RawItem = RawAsteroidData;
    type Item = AsteroidData;
    type ConversionError = DuplicateIdError;
    const FORMAT: ManifestFormat = ManifestFormat::Custom;

    fn from_raw_manifest(
        raw_manifest: Self::RawManifest,
        _world: &mut World,
    ) -> Result<Self, Self::ConversionError> {
        let entries = raw_manifest.raw_data.into_iter().map(|raw_item| {
            let id = AsteroidDataId::from_name(&raw_item.name);

            let item = AsteroidData {
                name: raw_item.name,
                material: raw_item.material,
                amount: raw_item.amount_min..raw_item.amount_max,
                sprite: raw_item.sprite,
                sprite_color: raw_item.sprite_color,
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
