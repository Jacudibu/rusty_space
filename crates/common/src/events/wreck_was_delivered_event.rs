use crate::types::entity_wrappers::{StationEntity, WreckEntity};
use bevy::prelude::Message;

/// A ship has tugged a wreck to a station, which is going to take it apart.
#[derive(Message, Debug)]
pub struct WreckWasDeliveredEvent {
    pub wreck: WreckEntity,
    pub station: StationEntity,
}
