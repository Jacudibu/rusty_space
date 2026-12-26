use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, With};
use common::components::SectorContents;
use common::components::celestials::{Celestial, Star};
use common::types::entity_wrappers::SectorEntity;
use game_data::{ConstructableModuleId, ConstructableModules};

/// Knows which modules can be built in which sectors.
#[derive(SystemParam)]
pub struct ModuleRequirements<'w, 's> {
    modules: ConstructableModules<'w>,
    celestials: Query<'w, 's, &'static SectorContents<Celestial>>,
    stars: Query<'w, 's, (), With<Star>>,
}

impl ModuleRequirements<'_, '_> {
    pub fn are_met(&self, module: &ConstructableModuleId, sector: SectorEntity) -> bool {
        !self.modules.requires_star(module) || self.has_star(sector)
    }

    fn has_star(&self, sector: SectorEntity) -> bool {
        self.celestials
            .get(sector.into())
            .is_ok_and(|x| x.iter().any(|x| self.stars.contains(x.into())))
    }
}
