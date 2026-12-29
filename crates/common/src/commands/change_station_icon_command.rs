use crate::components::StationIcon;
use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;

/// Changes what a station looks like on the map.
#[derive(Message)]
pub struct ChangeStationIconCommand {
    pub station: StationEntity,
    pub icon: StationIcon,
}
