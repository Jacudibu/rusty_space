use bevy::prelude::Resource;
use common::components::StationIcon;
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::NextPersistentIds;
use game_data::{
    ConstructableModuleId, ConstructableModules, DOCKING_MODULE_T0_ID, ModuleKind,
    SILICA_PRODUCTION_MODULE_T0_ID, STORAGE_MODULE_T0_ID,
};

/// The station that's going to be placed next. Persists after placement, so it's easy to build the same thing multiple times.
#[derive(Resource)]
pub struct PlannedStation {
    /// Whatever the player has typed so far, which might be nothing at all. The station is going to be called [Self::name].
    pub entered_name: String,
    pub icon: StationIcon,
    /// Everything it's going to consist of. There's nothing else yet.
    pub modules: ModuleChanges,
}

impl Default for PlannedStation {
    fn default() -> Self {
        let modules = [
            ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
            ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID),
            ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID),
        ];
        Self {
            entered_name: Self::DEFAULT_NAME.into(),
            icon: StationIcon::default(),
            modules: ModuleChanges {
                amounts: modules.map(|x| (x, 1)).into(),
                build_order: vec![ModuleKind::Storage, ModuleKind::DockingBay],
            },
        }
    }
}

impl PlannedStation {
    const DEFAULT_NAME: &'static str = "Fancy Station";

    pub fn is_empty(&self) -> bool {
        self.modules.amounts.values().all(|x| *x == 0)
    }

    /// All of its modules, in the order in which they are going to be built.
    pub fn build_order(&self, modules: &ConstructableModules) -> Vec<ConstructableModuleId> {
        let mut plan = ModulePlan::default();
        // Nobody else is ever going to see these ids
        let mut next_ids = NextPersistentIds::default();
        plan.apply(&self.modules, |x| modules.kind(x), &mut next_ids);
        plan.build_order().iter().map(|x| x.module).collect()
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
}
