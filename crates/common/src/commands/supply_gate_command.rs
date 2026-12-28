use crate::types::entity_wrappers::GateEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;

/// Decides whether the traders of a faction deliver goods to a closed gate on their own.
/// Ignored if somebody has already opened it.
#[derive(Message)]
pub struct SupplyGateCommand {
    pub gate: GateEntity,
    pub faction: PersistentFactionId,
    pub is_enabled: bool,
}
