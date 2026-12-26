use crate::session_data::ShipConfiguration;
use crate::session_data::ship_configs::version::Version;
use crate::types::persistent_entity_id::PersistentFactionId;
use std::collections::BTreeMap;

/// Something that can be ordered at a shipyard.
///
/// Keeps track of all versions which have been created over time, as ships don't change just because somebody has come
/// up with a better design. Older versions which are no longer in use could be deleted without anything breaking.
#[derive(Clone)]
pub struct ShipTemplate {
    /// Nobody else is able to order or change it.
    /// If it doesn't belong to anyone, it's available to all factions, but none of them can change it.
    pub owner: Option<PersistentFactionId>,
    /// There might still be ships and orders which need it, so it's only hidden from everyone else.
    pub is_deleted: bool,
    versions: BTreeMap<Version, ShipConfiguration>,
}

impl ShipTemplate {
    /// There's always at least one version.
    pub fn new(owner: Option<PersistentFactionId>, first_version: ShipConfiguration) -> Self {
        Self {
            owner,
            is_deleted: false,
            versions: BTreeMap::from([(first_version.id.version, first_version)]),
        }
    }

    pub fn latest(&self) -> &ShipConfiguration {
        let latest = self.versions.values().next_back();
        latest.expect("There should always be at least one version")
    }

    pub fn get_version(&self, version: &Version) -> Option<&ShipConfiguration> {
        self.versions.get(version)
    }

    /// From the oldest to the latest one.
    pub fn versions(&self) -> impl Iterator<Item = &ShipConfiguration> {
        self.versions.values()
    }

    /// Adds a new [ShipConfiguration], which is the latest one from now on.
    pub fn add_as_latest(&mut self, value: ShipConfiguration) {
        debug_assert!(value.id.version > self.latest().id.version);
        self.versions.insert(value.id.version, value);
    }

    #[inline]
    #[must_use]
    pub fn next_version(&self) -> Version {
        self.latest().id.version.next()
    }

    /// Whether this faction may order it.
    #[must_use]
    pub fn is_available_to(&self, faction: PersistentFactionId) -> bool {
        !self.is_deleted && self.owner.is_none_or(|x| x == faction)
    }
}
