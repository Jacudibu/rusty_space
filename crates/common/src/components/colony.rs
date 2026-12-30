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
///
/// There's a separate deadline for everything that could be done right now. That's always at least one of them.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct FoundingDeadlines {
    /// Somebody has to deliver something until then. None if all materials are already there.
    pub delivery: Option<SimulationTimestamp>,
    /// Somebody has to build something until then. None if there aren't enough materials to continue.
    pub construction: Option<SimulationTimestamp>,
    /// How many items still had to be delivered during the last tick.
    pub missing_items: u32,
}

impl FoundingDeadlines {
    /// They start as soon as the simulation has taken a look at the construction site for the first time.
    pub fn new(missing_items: u32) -> Self {
        Self {
            delivery: None,
            construction: None,
            missing_items,
        }
    }

    /// From 0 to 1. The first half are all the materials, and the second half is building something out of them.
    pub fn progress(&self, site: &ConstructionSite, modules: &ConstructableModules) -> f32 {
        let queued = site.build_order.iter().map(|x| x.module);
        let materials: u32 = modules.required_materials(queued).values().sum();
        let delivered = 1.0 - self.missing_items as f32 / materials.max(1) as f32;

        let module = site.build_order.first();
        let build_power = module
            .and_then(|x| modules.get(&x.module))
            .map_or(1, |x| x.required_build_power);
        let built = site.current_build_progress / build_power as f32;
        ((delivered + built) / 2.0).clamp(0.0, 1.0)
    }

    pub fn have_passed(&self, now: CurrentSimulationTimestamp) -> bool {
        let mut deadlines = [self.delivery, self.construction].into_iter().flatten();
        deadlines.any(|x| now.has_passed(x))
    }
}
