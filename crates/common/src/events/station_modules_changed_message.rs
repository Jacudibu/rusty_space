use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

/// Needs to be sent whenever the modules of a station or the recipes assigned to them have changed.
#[derive(Message)]
pub struct StationModulesChangedMessage {
    pub station: StationEntity,
}
