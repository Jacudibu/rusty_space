use crate::Id;
use bevy::platform::collections::HashMap;
use bevy::platform::collections::hash_map::Iter;
use bevy::prelude::Resource;
use serde::de::DeserializeOwned;
use std::ops::Index;
use std::path::{Path, PathBuf};

/// Something that's defined in the data files.
pub trait ManifestEntry: DeserializeOwned + Send + Sync + 'static {
    /// The name of the folder with all entries of this kind. Every entry has its own file in there.
    const DIRECTORY: &'static str;
}

/// All entries of the same kind. These never change during gameplay.
#[derive(Resource)]
pub struct Manifest<T> {
    entries: HashMap<Id<T>, T>,
    /// Ids don't know their name, but error messages should be readable.
    files: HashMap<Id<T>, PathBuf>,
}

impl<T> Manifest<T> {
    #[must_use]
    #[inline]
    pub fn get(&self, id: &Id<T>) -> Option<&T> {
        self.entries.get(id)
    }

    #[must_use]
    pub fn contains(&self, id: &Id<T>) -> bool {
        self.entries.contains_key(id)
    }

    /// The file which defines this entry. Those that were created in code don't have one.
    #[must_use]
    pub fn file(&self, id: &Id<T>) -> Option<&Path> {
        self.files.get(id).map(|x| x.as_path())
    }

    pub(crate) fn insert(&mut self, id: Id<T>, entry: T, file: PathBuf) {
        self.entries.insert(id, entry);
        self.files.insert(id, file);
    }

    /// All entries, in no particular order.
    #[must_use]
    #[inline]
    pub fn iter(&self) -> Iter<'_, Id<T>, T> {
        self.entries.iter()
    }
}

impl<T> Default for Manifest<T> {
    fn default() -> Self {
        Self {
            entries: HashMap::default(),
            files: HashMap::default(),
        }
    }
}

impl<T> FromIterator<(Id<T>, T)> for Manifest<T> {
    fn from_iter<I: IntoIterator<Item = (Id<T>, T)>>(entries: I) -> Self {
        Self {
            entries: entries.into_iter().collect(),
            files: HashMap::default(),
        }
    }
}

impl<T> Index<&Id<T>> for Manifest<T> {
    type Output = T;

    fn index(&self, index: &Id<T>) -> &Self::Output {
        &self.entries[index]
    }
}

impl<T> Index<Id<T>> for Manifest<T> {
    type Output = T;

    fn index(&self, index: Id<T>) -> &Self::Output {
        &self.entries[&index]
    }
}
