use crate::components::Rotation;
use crate::session_data::ShipConfigId;
use crate::types::sector_position::SectorPosition;
use bevy::prelude::Message;
use game_data::ItemId;
use std::collections::BTreeMap;

/// A ship has been destroyed, but enough of it is left to form a [Wreck](crate::components::Wreck).
#[derive(Message, Debug)]
pub struct ShipBecameAWreckEvent {
    pub config_id: ShipConfigId,
    pub position: SectorPosition,
    pub rotation: Rotation,
    /// What can still be recovered from the ship itself.
    pub parts: BTreeMap<ItemId, u32>,
    /// Whatever is left of its cargo. There might be nothing at all.
    pub items: Vec<(ItemId, u32)>,
}
