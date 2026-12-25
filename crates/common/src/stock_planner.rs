use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::session_data::ShipConfigurationManifest;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use economy::{ItemFlows, StockPlan};
use game_data::{ConstructableModuleId, ItemManifest, ProductionModuleManifest, RecipeManifest};

/// Figures out what stations need to store and trade in order to keep all their modules running.
#[derive(SystemParam)]
pub struct StockPlanner<'w> {
    pub items: Res<'w, ItemManifest>,
    recipes: Res<'w, RecipeManifest>,
    production_modules: Res<'w, ProductionModuleManifest>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
}

impl StockPlanner<'_> {
    /// Creates a plan for a station with the provided modules.
    /// Use `planned_modules` to figure out what's going to happen once they have been built.
    pub fn create_plan(
        &self,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
        planned_modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> StockPlan {
        let mut flows = ItemFlows::default();
        let mut has_shipyard = shipyard.is_some_and(|x| !x.modules.is_empty());

        for module in planned_modules {
            match module {
                ConstructableModuleId::ProductionModule(id) => {
                    let recipes: Vec<_> = self
                        .production_modules
                        .get(&id)
                        .iter()
                        .flat_map(|x| &x.available_recipes)
                        .filter_map(|x| self.recipes.get(x))
                        .collect();
                    flows.add_production(&recipes, 1);
                }
                ConstructableModuleId::ShipyardModule(_) => has_shipyard = true,
                // These don't need anything to work
                ConstructableModuleId::StorageModule(_)
                | ConstructableModuleId::DockingModule(_) => {}
            }
        }

        for module in production.iter().flat_map(|x| x.modules.values()) {
            let recipes: Vec<_> = module
                .queued_recipes
                .iter()
                .filter_map(|x| self.recipes.get(&x.recipe))
                .collect();
            flows.add_production(&recipes, module.amount);
        }

        if has_shipyard {
            // Any ship might get ordered at any time, so materials for all of them should be in stock.
            for configuration in self.ship_configurations.iter_latest() {
                flows.add_occasional_demand(&configuration.computed_stats.required_materials);
            }
        }

        flows.into()
    }
}
