use crate::components::Sunlight;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Component, Res};
use game_data::{
    ItemId, PlanetBuildingKind, PlanetBuildingManifest, PlanetClimateId, PlanetClimateManifest,
    ProducerId, ProductionModuleManifest, RecipeId, Tier,
};

/// The climate of the planet below a colony. Doesn't exist in space.
///
/// It follows from things that never change, so there's no need to save it.
#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct ColonyClimate(pub PlanetClimateId);

/// Everything around a station that makes some of its modules faster or slower.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalConditions {
    pub sunlight: Option<Sunlight>,
    pub climate: Option<PlanetClimateId>,
}

/// The same thing for queries.
#[derive(QueryData)]
pub struct LocalConditionsQuery {
    sunlight: Option<&'static Sunlight>,
    climate: Option<&'static ColonyClimate>,
}

impl LocalConditionsQueryItem<'_, '_> {
    pub fn get(&self) -> LocalConditions {
        LocalConditions {
            sunlight: self.sunlight.copied(),
            climate: self.climate.map(|x| x.0),
        }
    }
}

/// Knows everything about modules and buildings which produce something.
#[derive(SystemParam)]
pub struct Producers<'w> {
    modules: Res<'w, ProductionModuleManifest>,
    buildings: Res<'w, PlanetBuildingManifest>,
    climates: Res<'w, PlanetClimateManifest>,
}

impl Producers<'_> {
    /// Everything it's able to make. There's nothing if it doesn't exist.
    pub fn recipes_of(&self, producer: &ProducerId) -> &[RecipeId] {
        match producer {
            ProducerId::Module(id) => {
                let module = self.modules.get(id);
                module.map_or(&[], |x| &x.available_recipes)
            }
            ProducerId::Building(id) => {
                let recipe = self.buildings.get(id).and_then(|x| x.kind.recipe());
                recipe.map_or(&[], std::slice::from_ref)
            }
        }
    }

    /// What the workers in there need to do their job.
    pub fn utilities_of(&self, producer: &ProducerId) -> Option<ItemId> {
        match producer {
            ProducerId::Module(id) => self.modules.get(id).map(|x| x.utilities),
            ProducerId::Building(id) => self.buildings.get(id).and_then(|x| x.utilities),
        }
    }

    /// Whether there's anything whose workers need this.
    pub fn is_utility(&self, item: &ItemId) -> bool {
        let modules = self.modules.iter().map(|(_, x)| x.utilities);
        let buildings = self.buildings.iter().filter_map(|(_, x)| x.utilities);
        modules.chain(buildings).any(|x| x == *item)
    }

    /// There's only one version of every building.
    pub fn tier_of(&self, producer: &ProducerId) -> Option<Tier> {
        match producer {
            ProducerId::Module(id) => self.modules.get(id).map(|x| x.tier),
            ProducerId::Building(_) => None,
        }
    }

    /// How fast it works over there, in percent.
    pub fn speed_of(&self, producer: &ProducerId, conditions: LocalConditions) -> u32 {
        let from_sunlight = conditions.sunlight.map_or(100, |x| x.percent());
        match producer {
            ProducerId::Module(id) => match self.modules.get(id) {
                Some(module) if module.requires_star => from_sunlight,
                _ => 100,
            },
            ProducerId::Building(id) => match self.buildings.get(id).map(|x| x.kind) {
                Some(PlanetBuildingKind::SolarPower { .. }) => from_sunlight,
                Some(PlanetBuildingKind::Mine { ore, .. }) => {
                    let climate = conditions.climate.and_then(|x| self.climates.get(&x));
                    climate.map_or(100, |x| x.mining_speed_for(&ore))
                }
                _ => 100,
            },
        }
    }
}
