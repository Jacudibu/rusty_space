use crate::types::entity_wrappers::StationEntity;
use bevy::prelude::Message;
use game_data::ConstructableModuleId;
use serde::{Deserialize, Serialize};

/// Changes which modules are going to be built for a station.
/// If there's no construction site yet, a new one will be created.
#[derive(Message)]
pub struct ChangeBuildOrderMessage {
    pub station: StationEntity,
    pub change: BuildOrderChange,
}

/// A single modification of a list of modules that are going to be built.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuildOrderChange {
    /// Adds another module to the end.
    Add(ConstructableModuleId),
    /// Removes the module at the given index.
    Remove(usize),
    /// Swaps the module at the given index with the one in front of it.
    MoveForward(usize),
}

impl BuildOrderChange {
    /// Changing the order isn't possible anymore for the first `modules_in_progress`.
    ///
    /// # Returns
    /// Whether the order has actually been changed.
    pub fn apply(
        &self,
        build_order: &mut Vec<ConstructableModuleId>,
        modules_in_progress: usize,
    ) -> bool {
        match *self {
            BuildOrderChange::Add(module) => build_order.push(module),
            BuildOrderChange::Remove(index) => {
                if index < modules_in_progress || index >= build_order.len() {
                    return false;
                }
                build_order.remove(index);
            }
            BuildOrderChange::MoveForward(index) => {
                if index <= modules_in_progress || index >= build_order.len() {
                    return false;
                }
                build_order.swap(index, index - 1);
            }
        }
        true
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{
        MOCK_SHIPYARD_MODULE_ID, REFINED_METALS_PRODUCTION_MODULE_ID, SILICA_PRODUCTION_MODULE_ID,
    };
    use rstest::rstest;

    const METALS: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_ID);
    const SILICA: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_ID);
    const SHIPYARD: ConstructableModuleId =
        ConstructableModuleId::ShipyardModule(MOCK_SHIPYARD_MODULE_ID);

    #[rstest]
    #[case::add(BuildOrderChange::Add(METALS), 0, Some(vec![METALS, SILICA, SHIPYARD, METALS]))]
    #[case::remove(BuildOrderChange::Remove(1), 0, Some(vec![METALS, SHIPYARD]))]
    #[case::remove_first(BuildOrderChange::Remove(0), 0, Some(vec![SILICA, SHIPYARD]))]
    #[case::remove_in_progress(BuildOrderChange::Remove(0), 1, None)]
    #[case::remove_missing(BuildOrderChange::Remove(3), 0, None)]
    #[case::move_forward(BuildOrderChange::MoveForward(1), 0, Some(vec![SILICA, METALS, SHIPYARD]))]
    #[case::move_behind_in_progress(BuildOrderChange::MoveForward(2), 1, Some(vec![METALS, SHIPYARD, SILICA]))]
    #[case::move_past_in_progress(BuildOrderChange::MoveForward(1), 1, None)]
    #[case::move_first(BuildOrderChange::MoveForward(0), 0, None)]
    #[case::move_missing(BuildOrderChange::MoveForward(3), 0, None)]
    fn apply(
        #[case] change: BuildOrderChange,
        #[case] modules_in_progress: usize,
        #[case] expected: Option<Vec<ConstructableModuleId>>,
    ) {
        let before = vec![METALS, SILICA, SHIPYARD];
        let mut build_order = before.clone();

        assert_eq!(
            expected.is_some(),
            change.apply(&mut build_order, modules_in_progress)
        );
        assert_eq!(expected.unwrap_or(before), build_order);
    }
}
