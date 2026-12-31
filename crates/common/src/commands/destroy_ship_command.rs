use crate::types::entity_wrappers::ShipEntity;
use bevy::prelude::Message;

/// Destroys a ship together with most of its cargo. Everything it has been working on will be cancelled.
#[derive(Message)]
pub struct DestroyShipCommand {
    pub ship: ShipEntity,
}
