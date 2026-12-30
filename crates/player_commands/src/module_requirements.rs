use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, With};
use common::components::celestials::{Celestial, Planet, Star};
use common::components::{PlanetSurface, SectorContents};
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use game_data::{
    ConstructableModuleId, ConstructableModules, PlanetBuildingError, PlanetBuildingId,
};

/// Knows which modules can be built in which sectors.
#[derive(SystemParam)]
pub struct ModuleRequirements<'w, 's> {
    modules: ConstructableModules<'w>,
    celestials: Query<'w, 's, &'static SectorContents<Celestial>>,
    stars: Query<'w, 's, (), With<Star>>,
    planets: Query<'w, 's, (&'static Planet, &'static PlanetSurface)>,
}

impl ModuleRequirements<'_, '_> {
    pub fn are_met(&self, module: &ConstructableModuleId, sector: SectorEntity) -> bool {
        !self.modules.requires_star(module) || self.has_star(sector)
    }

    /// Whether this can be built on a specific planet, no matter how many of them are already there.
    pub fn check_planet(
        &self,
        building: &PlanetBuildingId,
        planet: CelestialEntity,
    ) -> Result<(), PlanetBuildingError> {
        let building = self.modules.planet_buildings.get(building);
        let planet = self.planets.get(planet.into());
        let (Some(building), Ok((planet, surface))) = (building, planet) else {
            return Err(PlanetBuildingError::WrongClimate);
        };
        building.check(&surface.climate().id(), &planet.ores)
    }

    fn has_star(&self, sector: SectorEntity) -> bool {
        self.celestials
            .get(sector.into())
            .is_ok_and(|x| x.iter().any(|x| self.stars.contains(x.into())))
    }
}
