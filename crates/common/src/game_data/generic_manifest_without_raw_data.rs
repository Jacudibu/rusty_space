use crate::game_data::loading::{DuplicateIdError, ManifestFile, collect_unique};
use bevy::asset::Asset;
use bevy::platform::collections::HashMap;
use bevy::platform::collections::hash_map::Iter;
use bevy::prelude::{Resource, TypePath, World};
use leafwing_manifest::identifier::Id;
use leafwing_manifest::manifest::{Manifest, ManifestFormat};
use serde::Deserialize;

/// Marker trait necessary for [`GenericManifestWithoutRawData`]
pub trait DataCanBeUsedAsRawData: Sized + Send + Sync + TypePath {
    /// The name of the file which contains this data.
    const FILE_NAME: &'static str;

    fn id(&self) -> Id<Self>;
    /// Used for error messages.
    fn name(&self) -> String;
}

/// The content of a data file: A simple list with all the entries.
#[derive(Asset, TypePath, Deserialize)]
#[serde(transparent)]
#[serde(bound = "Data: for<'a> Deserialize<'a>")]
pub struct RawDataList<Data: DataCanBeUsedAsRawData> {
    items: Vec<Data>,
}

/// Creating types based on this avoids writing the same boilerplate Manifest code for things which don't require intermediate data objects yet.
/// Once those are necessary, switch to [`GenericManifest`] and write a custom implementation for the Manifest trait.
///
/// Caveat: [`Data`] objects need to implement [`DataCanBeUsedAsRawData`] trait to make the compiler happy.
#[derive(Resource)]
pub struct GenericManifestWithoutRawData<Data: DataCanBeUsedAsRawData> {
    items: HashMap<Id<Data>, Data>,
}

impl<Data: DataCanBeUsedAsRawData> GenericManifestWithoutRawData<Data> {
    #[must_use]
    #[inline]
    pub fn get_by_ref(&self, id: &Id<Data>) -> Option<&Data> {
        self.items.get(id)
    }

    #[must_use]
    #[inline]
    pub fn iter(&self) -> Iter<'_, Id<Data>, Data> {
        self.items.iter()
    }
}

impl<Data: DataCanBeUsedAsRawData + for<'de> Deserialize<'de>> ManifestFile
    for GenericManifestWithoutRawData<Data>
{
    const FILE_NAME: &'static str = Data::FILE_NAME;
}

impl<Data: DataCanBeUsedAsRawData + for<'de> Deserialize<'de>> Manifest
    for GenericManifestWithoutRawData<Data>
{
    type RawManifest = RawDataList<Data>;
    type RawItem = Data;
    type Item = Data;
    type ConversionError = DuplicateIdError;
    const FORMAT: ManifestFormat = ManifestFormat::Custom;

    fn from_raw_manifest(
        raw_manifest: Self::RawManifest,
        _world: &mut World,
    ) -> Result<Self, Self::ConversionError> {
        let entries = raw_manifest.items.into_iter();
        Ok(Self {
            items: collect_unique(entries.map(|x| (x.id(), x.name(), x)))?,
        })
    }

    fn get(&self, id: Id<Self::Item>) -> Option<&Self::Item> {
        self.get_by_ref(&id)
    }
}
