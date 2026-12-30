use crate::types::sector_position::SectorPosition;
use bevy::prelude::Message;
use game_data::ItemId;

/// These items aren't part of any inventory anymore, and are going to end up inside a cargo crate.
#[derive(Message, Debug)]
pub struct CargoWasDroppedEvent {
    pub position: SectorPosition,
    pub items: Vec<(ItemId, u32)>,
}
