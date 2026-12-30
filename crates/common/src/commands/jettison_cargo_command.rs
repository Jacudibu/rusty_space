use crate::types::entity_wrappers::ShipEntity;
use bevy::prelude::Message;

/// The ship throws everything overboard, right where it is right now. It also stops whatever it was about to do, because
/// its cargo would still be reserved for that otherwise.
#[derive(Message)]
pub struct JettisonCargoCommand {
    pub ship: ShipEntity,
}
