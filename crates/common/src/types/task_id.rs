use serde::{Deserialize, Serialize};

/// Identifies a single task of a ship, no matter where in its [TaskQueue](crate::components::task_queue::TaskQueue) it is.
///
/// Positions within a queue change whenever a ship completes something. Players are always a bit behind the simulation,
/// even more so in multiplayer, so whatever they want to do with a task needs to refer to this id.
///
/// New ones are created by [NextPersistentIds](crate::types::persistent_entity_id::NextPersistentIds). They are the
/// same on every machine and never used twice. Ships go through a lot of tasks, that's why there are 64 bits.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub(crate) u64);
