use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

/// Decides whether a shipyard builds what fleets are missing. Ships that are already under construction aren't affected.
#[derive(Message)]
pub struct SupplyFleetsCommand {
    /// The station with the shipyard.
    pub station: StationEntity,
    pub is_enabled: bool,
}
