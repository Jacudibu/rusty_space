use bevy::prelude::Resource;
use game_data::{
    ConstructableModuleId, DOCKING_MODULE_ID, SILICA_PRODUCTION_MODULE_ID, STORAGE_MODULE_ID,
};

/// The station that's going to be placed next. Persists after placement, so it's easy to build the same thing multiple times.
#[derive(Resource)]
pub struct PlannedStation {
    /// Whatever the player has typed so far, which might be nothing at all. The station is going to be called [Self::name].
    pub entered_name: String,
    pub build_order: Vec<ConstructableModuleId>,
}

impl Default for PlannedStation {
    fn default() -> Self {
        Self {
            entered_name: Self::DEFAULT_NAME.into(),
            build_order: vec![
                ConstructableModuleId::StorageModule(STORAGE_MODULE_ID),
                ConstructableModuleId::DockingModule(DOCKING_MODULE_ID),
                ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_ID),
            ],
        }
    }
}

impl PlannedStation {
    const DEFAULT_NAME: &'static str = "Fancy Station";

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
