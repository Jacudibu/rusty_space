use crate::session_data::ship_configs::version::{INITIAL_VERSION, Version};
use game_data::Id;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};

#[derive(Serialize, Deserialize)]
#[serde(bound = "")]
pub struct VersionedId<T> {
    pub id: Id<T>,
    pub version: Version,
}

impl<T> VersionedId<T> {
    #[must_use]
    pub const fn from_name(name: &str) -> Self {
        Self::initial_version_of(Id::from_name(name))
    }

    #[must_use]
    pub const fn initial_version_of(id: Id<T>) -> Self {
        Self {
            id,
            version: INITIAL_VERSION,
        }
    }
}

impl<T> Hash for VersionedId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.version.hash(state);
    }
}

impl<T> PartialEq for VersionedId<T> {
    fn eq(&self, other: &Self) -> bool {
        other.id.eq(&self.id) && other.version.eq(&self.version)
    }
}

impl<T> Eq for VersionedId<T> {}

impl<T> Debug for VersionedId<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VersionedId")
            .field("id", &self.id)
            .field("version", &self.version)
            .finish()
    }
}

impl<T> Clone for VersionedId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for VersionedId<T> {}
