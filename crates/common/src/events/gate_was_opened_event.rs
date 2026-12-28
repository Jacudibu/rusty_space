use crate::types::entity_wrappers::GateEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Message;

/// Ships are able to use this gate and the one on the other side from now on. This never happens more than once per gate.
#[derive(Message)]
pub struct GateWasOpenedEvent {
    /// The one that has received all the goods.
    pub gate: GateEntity,
    /// Whoever has decided to open it.
    pub faction: PersistentFactionId,
}
