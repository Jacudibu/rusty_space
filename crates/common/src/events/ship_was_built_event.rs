use crate::types::entity_wrappers::ShipEntity;
use bevy::prelude::Message;

/// A new ship has just left the shipyard. It doesn't know what to do yet, unless it was built for a fleet.
/// There's no message for those.
#[derive(Message)]
pub struct ShipWasBuiltEvent {
    pub ship: ShipEntity,
}
