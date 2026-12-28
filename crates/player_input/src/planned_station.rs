use bevy::prelude::Resource;
use common::commands::BuildOrderChange;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::queued_module::QueuedModule;
use game_data::{
    ConstructableModuleId, DOCKING_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
    STORAGE_MODULE_T0_ID,
};

/// The station that's going to be placed next. Persists after placement, so it's easy to build the same thing multiple times.
#[derive(Resource)]
pub struct PlannedStation {
    /// Whatever the player has typed so far, which might be nothing at all. The station is going to be called [Self::name].
    pub entered_name: String,
    build_order: Vec<QueuedModule>,
    /// The simulation doesn't know anything about these modules yet, so their ids are only valid in here.
    next_ids: NextPersistentIds,
}

impl Default for PlannedStation {
    fn default() -> Self {
        let mut result = Self {
            entered_name: Self::DEFAULT_NAME.into(),
            build_order: Vec::new(),
            next_ids: NextPersistentIds::default(),
        };
        for module in [
            ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
            ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID),
            ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID),
        ] {
            result.change(BuildOrderChange::Add(module));
        }
        result
    }
}

impl PlannedStation {
    const DEFAULT_NAME: &'static str = "Fancy Station";

    pub fn build_order(&self) -> &[QueuedModule] {
        &self.build_order
    }

    pub fn modules(&self) -> impl Iterator<Item = ConstructableModuleId> {
        self.build_order.iter().map(|x| x.module)
    }

    pub fn change(&mut self, change: BuildOrderChange) {
        change.apply(&mut self.build_order, 0, &mut self.next_ids);
    }

    pub fn name(&self) -> &str {
        let name = self.entered_name.trim();
        if name.is_empty() {
            Self::DEFAULT_NAME
        } else {
            name
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case("Shipyard", "Shipyard")]
    #[case("  Shipyard ", "Shipyard")]
    #[case("", PlannedStation::DEFAULT_NAME)]
    #[case("  ", PlannedStation::DEFAULT_NAME)]
    fn stations_always_have_a_name(#[case] entered_name: &str, #[case] expected: &str) {
        let station = PlannedStation {
            entered_name: entered_name.into(),
            ..Default::default()
        };
        assert_eq!(expected, station.name());
    }

    #[test]
    fn only_the_chosen_module_is_removed() {
        let mut station = PlannedStation::default();
        let mut expected: Vec<_> = station.modules().collect();

        for index in (0..expected.len()).rev() {
            let id = station.build_order()[index].id;
            station.change(BuildOrderChange::Remove(id));
            expected.remove(index);
            assert_eq!(expected, station.modules().collect::<Vec<_>>());
        }
    }
}
