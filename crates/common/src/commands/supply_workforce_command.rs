use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;
use game_data::ItemId;

/// Decides whether the workers of a station get something they want.
#[derive(Message)]
pub struct SupplyWorkforceCommand {
    pub station: StationEntity,
    pub item: ItemId,
    pub is_enabled: bool,
}
