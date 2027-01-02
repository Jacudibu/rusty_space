use crate::types::entity_wrappers::GeneratorEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;
use game_data::{GeneratorUpgradeId, ItemId};
use serde::{Deserialize, Serialize};

/// Adds something to a generator, or takes it away again.
/// Ignored if the generator doesn't belong to this faction, or if there's no way to do that.
#[derive(Message)]
pub struct ChangeGeneratorUpgradesCommand {
    pub generator: GeneratorEntity,
    pub faction: PersistentFactionId,
    pub change: GeneratorUpgradeChange,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum GeneratorUpgradeChange {
    Add {
        upgrade: GeneratorUpgradeId,
        /// What other asteroids turn into, if that's what the upgrade does.
        ore: Option<ItemId>,
    },
    /// Only removes one of them, in case there are several.
    Remove { upgrade: GeneratorUpgradeId },
}
