use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;
use game_data::ConstructableModuleId;

/// Removes a single module of a station.
/// Nothing happens if that's not possible, see [ModuleCounts](crate::types::module_counts::ModuleCounts).
#[derive(Message)]
pub struct TearDownModuleCommand {
    pub station: StationEntity,
    pub module: ConstructableModuleId,
}
