use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

/// Destroys a station together with its construction site and most of its goods. Docked ships survive.
#[derive(Message)]
pub struct DestroyStationCommand {
    pub station: StationEntity,
}
