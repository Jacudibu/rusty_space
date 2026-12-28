use crate::types::entity_wrappers::GateEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;

/// Opens a gate and the one on the other side. All required goods should already be there.
/// Ignored if somebody else was faster.
#[derive(Message)]
pub struct OpenGateCommand {
    pub gate: GateEntity,
    pub faction: PersistentFactionId,
}
