use crate::Id;
use bevy::platform::collections::HashMap;
use bevy::platform::collections::hash_map::Iter;
use bevy::prelude::Resource;
use serde::de::DeserializeOwned;
use std::fmt::{Display, Formatter};
use std::ops::Index;

/// Something that's defined in the data files.
pub trait ManifestEntry: Sized + Send + Sync + 'static {
    /// The name of the file which contains all entries of this kind.
    const FILE_NAME: &'static str;

    /// What's actually written in the file. Can be `Self` if there's nothing to convert.
    type Raw: DeserializeOwned + Into<Self>;

    fn id(&self) -> Id<Self>;

    /// Used for error messages.
    fn name(&self) -> String;
}

/// All entries of the same kind. These never change during gameplay.
#[derive(Resource)]
pub struct Manifest<T> {
    entries: HashMap<Id<T>, T>,
}

/// Every entry needs to have its own id.
#[derive(Debug)]
pub struct DuplicateIdError {
    name: String,
}

impl Display for DuplicateIdError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "There's more than one entry with the id of '{}'",
            self.name
        )
    }
}

impl std::error::Error for DuplicateIdError {}

impl<T: ManifestEntry> Manifest<T> {
    pub fn new(entries: impl IntoIterator<Item = T>) -> Result<Self, DuplicateIdError> {
        let mut result = HashMap::new();
        for entry in entries {
            if let Some(duplicate) = result.insert(entry.id(), entry) {
                return Err(DuplicateIdError {
                    name: duplicate.name(),
                });
            }
        }
        Ok(Self { entries: result })
    }
}

impl<T> Manifest<T> {
    #[must_use]
    #[inline]
    pub fn get(&self, id: &Id<T>) -> Option<&T> {
        self.entries.get(id)
    }

    /// All entries, in no particular order.
    #[must_use]
    #[inline]
    pub fn iter(&self) -> Iter<'_, Id<T>, T> {
        self.entries.iter()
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
