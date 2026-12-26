use crate::session_data::ShipTemplateId;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies a single entry inside the queue of a shipyard, no matter where it is or how many of its ships are left.
///
/// It exists for the same reason as a [QueuedModuleId](crate::types::queued_module::QueuedModuleId): Orders move as soon
/// as the ones in front of them are done, and players only find out about that a moment later.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShipOrderId(pub(crate) u64);

pub(crate) static NEXT_SHIP_ORDER_ID: AtomicU64 = AtomicU64::new(0);

impl ShipOrderId {
    /// Only meant to be used whilst building a new universe.
    /// Use [NextPersistentIds] for everything that's created whilst the simulation is running.
    ///
    /// [NextPersistentIds]: crate::types::persistent_entity_id::NextPersistentIds
    pub fn next() -> Self {
        Self(NEXT_SHIP_ORDER_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// A single entry inside the queue of a shipyard: ships which all look the same.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct ShipOrder {
    pub id: ShipOrderId,
    /// Always refers to its latest version, so players are still able to improve the design of ships they have already ordered.
    pub template: ShipTemplateId,
    /// How many ships are left. Doesn't include those that are already under construction.
    pub amount: NonZeroU32,
}
