use crate::components::ConstructionSite;
use crate::simulation_time::{CurrentSimulationTimestamp, SimulationTimestamp};
use crate::types::entity_wrappers::{CelestialEntity, StationEntity};
use bevy::prelude::{Component, Entity};
use game_data::ConstructableModules;

/// Colonies are [Stations](super::Station) which don't float through space, but sit on top of a planet.
///
/// This is a [Bevy relationship](bevy::ecs::relationship), so the planet always has a matching [HasColony].
#[derive(Component)]
#[component(immutable)]
#[relationship(relationship_target = HasColony)]
pub struct OnPlanet(Entity);

impl OnPlanet {
    pub fn new(planet: CelestialEntity) -> Self {
        Self(planet.into())
    }

    pub fn planet(&self) -> CelestialEntity {
        self.0.into()
    }
}

/// Somebody has already settled on this planet, or is about to do so. There's only space for one of them.
/// This is kept up to date by Bevy, and doesn't exist if the planet is free.
#[derive(Component)]
#[relationship_target(relationship = OnPlanet)]
pub struct HasColony(Entity);

impl HasColony {
    pub fn colony(&self) -> StationEntity {
        self.0.into()
    }
}

/// Construction sites on planets which don't have a spaceport yet need to make some progress every now and then.
/// Otherwise, they would block the planet for everyone else.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct FoundingDeadline {
    /// Somebody has to build something until then, no matter whether there are enough materials.
    /// None until the simulation has taken a look at the construction site for the first time.
    pub construction: Option<SimulationTimestamp>,
    /// How many items still had to be delivered during the last tick.
    pub missing_items: u32,
}

impl FoundingDeadline {
    pub fn new(missing_items: u32) -> Self {
        Self {
            construction: None,
            missing_items,
        }
    }

    /// From 0 to 1. The first half are all the materials, and the second half is building something out of them.
    pub fn progress(&self, site: &ConstructionSite, modules: &ConstructableModules) -> f32 {
        let queued = site.build_order.iter().map(|x| x.module);
        let materials: u32 = modules
            .required_materials(queued, site.costs)
            .values()
            .sum();
        let delivered = 1.0 - self.missing_items as f32 / materials.max(1) as f32;

        let module = site.current_module(modules);
        let build_power = module.map_or(1, |x| x.required_build_power);
        let built = site.current_build_progress() / build_power as f32;
        ((delivered + built) / 2.0).clamp(0.0, 1.0)
    }

    pub fn has_passed(&self, now: CurrentSimulationTimestamp) -> bool {
        self.construction.is_some_and(|x| now.has_passed(x))
    }
}
