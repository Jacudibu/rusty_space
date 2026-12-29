use crate::types::entity_wrappers::StationEntity;
use crate::types::module_plan::ModuleChanges;
use bevy::prelude::Message;

/// Changes which modules a station is going to have.
/// If there's something to build and no construction site yet, a new one will be created.
#[derive(Message)]
pub struct ChangeModulesCommand {
    pub station: StationEntity,
    pub changes: ModuleChanges,
}
