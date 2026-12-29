use crate::types::local_hex_position::LocalHexPosition;
use crate::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
use bevy::prelude::Message;

/// Sent whenever somebody has placed a new, empty station.
#[derive(Message)]
pub struct StationWasPlacedEvent {
    pub station: PersistentStationId,
    pub faction: PersistentFactionId,
    /// Where it was placed. It might already have moved on.
    pub position: LocalHexPosition,
}
