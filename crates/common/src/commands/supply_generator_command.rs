use crate::types::entity_wrappers::GeneratorEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;

/// Decides whether the traders of a faction deliver energy cells to a generator on their own.
/// Ignored if the generator belongs to someone else.
#[derive(Message)]
pub struct SupplyGeneratorCommand {
    pub generator: GeneratorEntity,
    pub faction: PersistentFactionId,
    pub is_enabled: bool,
}
