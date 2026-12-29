use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

/// Removes a station that has just been placed, as long as nobody has added anything to it.
#[derive(Message)]
pub struct RemoveEmptyStationCommand {
    pub station: StationEntity,
}
