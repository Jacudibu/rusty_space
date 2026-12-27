use crate::types::entity_wrappers::StationEntity;
use crate::types::persistent_entity_id::NextPersistentIds;
use crate::types::queued_module::{QueuedModule, QueuedModuleId};
use bevy::prelude::Message;
use game_data::ConstructableModuleId;
use serde::{Deserialize, Serialize};

/// Changes which modules are going to be built for a station.
/// If there's no construction site yet, a new one will be created.
#[derive(Message)]
pub struct ChangeBuildOrderCommand {
    pub station: StationEntity,
    pub change: BuildOrderChange,
}

/// A single modification of a list of modules that are going to be built.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuildOrderChange {
    /// Adds another module to the end.
    Add(ConstructableModuleId),
    /// Removes a module.
    Remove(QueuedModuleId),
    /// Swaps a module with the one in front of it.
    MoveForward(QueuedModuleId),
}

impl BuildOrderChange {
    /// Changing the order isn't possible anymore for the first `modules_in_progress`.
    /// Nothing happens if the module has already been finished or removed.
    ///
    /// # Returns
    /// Whether the order has actually been changed.
    pub fn apply(
        &self,
        build_order: &mut Vec<QueuedModule>,
        modules_in_progress: usize,
        next_ids: &mut NextPersistentIds,
    ) -> bool {
        let find = |id| {
            build_order
                .iter()
                .position(|x| x.id == id)
                .filter(|x| *x >= modules_in_progress)
        };

        match *self {
            BuildOrderChange::Add(module) => build_order.push(next_ids.queued_module(module)),
            BuildOrderChange::Remove(id) => {
                let Some(index) = find(id) else {
                    return false;
                };
                build_order.remove(index);
            }
            BuildOrderChange::MoveForward(id) => {
                let Some(index) = find(id).filter(|x| *x > modules_in_progress) else {
                    return false;
                };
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
        REFINED_METALS_PRODUCTION_MODULE_T0_ID, SHIPYARD_MODULE_T0_ID,
        SILICA_PRODUCTION_MODULE_T0_ID,
    };
    use rstest::rstest;

    const METALS: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);
    const SILICA: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID);
    const SHIPYARD: ConstructableModuleId =
        ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);

    const FINISHED: QueuedModuleId = QueuedModuleId(0);
    const FIRST: QueuedModuleId = QueuedModuleId(1);
    const SECOND: QueuedModuleId = QueuedModuleId(2);
    const THIRD: QueuedModuleId = QueuedModuleId(3);
    const NEW: QueuedModuleId = QueuedModuleId(4);

    /// The first and the last one are the same kind of module.
    #[rstest]
    #[case::add(BuildOrderChange::Add(SILICA), 0, Some(vec![FIRST, SECOND, THIRD, NEW]))]
    #[case::remove(BuildOrderChange::Remove(SECOND), 0, Some(vec![FIRST, THIRD]))]
    #[case::remove_first(BuildOrderChange::Remove(FIRST), 0, Some(vec![SECOND, THIRD]))]
    #[case::remove_last(BuildOrderChange::Remove(THIRD), 0, Some(vec![FIRST, SECOND]))]
    #[case::remove_in_progress(BuildOrderChange::Remove(FIRST), 1, None)]
    #[case::remove_finished(BuildOrderChange::Remove(FINISHED), 0, None)]
    #[case::move_forward(BuildOrderChange::MoveForward(SECOND), 0, Some(vec![SECOND, FIRST, THIRD]))]
    #[case::move_behind_in_progress(BuildOrderChange::MoveForward(THIRD), 1, Some(vec![FIRST, THIRD, SECOND]))]
    #[case::move_past_in_progress(BuildOrderChange::MoveForward(SECOND), 1, None)]
    #[case::move_in_progress(BuildOrderChange::MoveForward(FIRST), 1, None)]
    #[case::move_first(BuildOrderChange::MoveForward(FIRST), 0, None)]
    #[case::move_finished(BuildOrderChange::MoveForward(FINISHED), 0, None)]
    fn apply(
        #[case] change: BuildOrderChange,
        #[case] modules_in_progress: usize,
        #[case] expected: Option<Vec<QueuedModuleId>>,
    ) {
        let mut next_ids = NextPersistentIds::default();
        let mut build_order: Vec<_> = [SHIPYARD, METALS, SILICA, METALS]
            .map(|x| next_ids.queued_module(x))
            .into();
        build_order.remove(0);
        let before = build_order.clone();

        assert_eq!(
            expected.is_some(),
            change.apply(&mut build_order, modules_in_progress, &mut next_ids)
        );
        let modules = [METALS, SILICA, METALS, SILICA];
        let expected = expected.map_or(before, |ids| {
            ids.iter()
                .map(|id| QueuedModule {
                    id: *id,
                    module: modules[id.0 as usize - 1],
                })
                .collect()
        });
        assert_eq!(expected, build_order);
    }
}
