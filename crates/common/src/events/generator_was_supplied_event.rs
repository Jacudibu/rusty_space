use crate::types::entity_wrappers::GeneratorEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;

/// Somebody has delivered energy cells to a generator. If it has been dormant, they have just claimed its sector.
#[derive(Message)]
pub struct GeneratorWasSuppliedEvent {
    pub generator: GeneratorEntity,
    /// The owner of the ship.
    pub faction: PersistentFactionId,
}
