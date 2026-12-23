use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::session_data::ShipConfigurationManifest;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use economy::{ItemFlows, StockPlan};
use game_data::{ItemManifest, RecipeManifest};

/// Figures out what stations need to store and trade in order to keep all their modules running.
#[derive(SystemParam)]
pub struct StockPlanner<'w> {
    pub items: Res<'w, ItemManifest>,
    recipes: Res<'w, RecipeManifest>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
}

impl StockPlanner<'_> {
    pub fn create_plan(
        &self,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
    ) -> StockPlan {
        let mut flows = ItemFlows::default();

        for module in production.iter().flat_map(|x| x.modules.values()) {
            let recipes: Vec<_> = module
                .queued_recipes
                .iter()
                .filter_map(|x| self.recipes.get_by_ref(&x.recipe))
                .collect();
            flows.add_production(&recipes, module.amount);
        }

        if shipyard.is_some_and(|x| !x.modules.is_empty()) {
            // Any ship might get ordered at any time, so materials for all of them should be in stock.
            for configuration in self.ship_configurations.iter_latest() {
                flows.add_occasional_demand(&configuration.computed_stats.required_materials);
            }
        }

        flows.into()
    }
}
