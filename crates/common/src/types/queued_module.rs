use game_data::ConstructableModuleId;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies a single entry of a build order, no matter where it is or how many modules of the same kind there are.
///
/// Positions change whenever a module is finished. Players are always a bit behind the simulation, so whatever they want
/// to do with a module needs to refer to this id. It's the same idea as a [TaskId](crate::types::task_id::TaskId).
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueuedModuleId(pub(crate) u64);

pub(crate) static NEXT_QUEUED_MODULE_ID: AtomicU64 = AtomicU64::new(0);

impl QueuedModuleId {
    /// Only meant to be used whilst building a new universe.
    /// Use [NextPersistentIds] for everything that's created whilst the simulation is running.
    ///
    /// [NextPersistentIds]: crate::types::persistent_entity_id::NextPersistentIds
    pub fn next() -> Self {
        Self(NEXT_QUEUED_MODULE_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// A single entry of a build order.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct QueuedModule {
    pub id: QueuedModuleId,
    pub module: ConstructableModuleId,
}
