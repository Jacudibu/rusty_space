use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

#[derive(Message)]
pub struct RenameStationCommand {
    pub station: StationEntity,
    pub name: String,
}
