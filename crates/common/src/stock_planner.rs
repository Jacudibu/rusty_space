use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::components::{IconImage, IconPicture, IconSign, Workforce};
use crate::producers::{LocalConditions, Producers};
use crate::workforce_demand::WorkforceDemand;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use economy::{ItemFlows, StockPlan, StockUsage};
use game_data::{
    ConstructableModuleId, ItemManifest, ProducerId, RecipeData, RecipeId, RecipeManifest,
    SPACEPORT_ID, ShipHullManifest, ShipWeaponManifest,
};

/// Figures out what stations need to store and trade in order to keep all their modules running, and everyone inside happy.
#[derive(SystemParam)]
pub struct StockPlanner<'w> {
    pub items: Res<'w, ItemManifest>,
    recipes: Res<'w, RecipeManifest>,
    ship_hulls: Res<'w, ShipHullManifest>,
    ship_weapons: Res<'w, ShipWeaponManifest>,
    workforce_demand: WorkforceDemand<'w>,
}

impl StockPlanner<'_> {
    pub fn producers(&self) -> &Producers<'_> {
        &self.workforce_demand.producers
    }

    /// What stations look like as long as nobody has decided about it.
    /// Shows something these modules are selling, or a ship if there's nothing but a shipyard.
    pub fn choose_icon(
        &self,
        modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> IconImage {
        let mut has_shipyard = false;
        let mut has_spaceport = false;
        // Every colony has a spaceport, so that doesn't say anything about it
        let spaceport = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
        let modules = modules.into_iter().filter(|x| {
            has_spaceport |= *x == spaceport;
            *x != spaceport
        });
        let modules = modules.inspect(|x| {
            has_shipyard |= matches!(x, ConstructableModuleId::ShipyardModule(_));
        });
        let plan = self.create_plan(None, None, None, LocalConditions::default(), modules);
        let mut items = plan.items();
        match items.find(|(_, x)| matches!(x, StockUsage::Sell | StockUsage::SellSurplus)) {
            Some((item, _)) => IconImage::Item(item),
            None if has_shipyard => IconImage::Picture(IconPicture::Fighter),
            // There are no other buildings yet
            None if has_spaceport => IconImage::Sign(IconSign::Flag),
            None => IconImage::Picture(IconPicture::Unknown),
        }
    }

    /// Creates a plan for a station with the provided modules. Without a workforce, new workers get everything they want.
    /// Use `planned_modules` to figure out what's going to happen once they have been built.
    pub fn create_plan(
        &self,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
        workforce: Option<&Workforce>,
        conditions: LocalConditions,
        planned_modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> StockPlan {
        let producers = &self.workforce_demand.producers;
        let mut flows = ItemFlows::default();
        let mut has_shipyard = shipyard.is_some_and(|x| !x.modules.is_empty());
        let mut workers = self.workforce_demand.workers_of(production, shipyard);

        for module in planned_modules {
            self.workforce_demand.add_module(&mut workers, module, 1);
            let producer = match module {
                ConstructableModuleId::ProductionModule(id) => ProducerId::Module(id),
                ConstructableModuleId::PlanetBuilding(id) => ProducerId::Building(id),
                ConstructableModuleId::ShipyardModule(_) => {
                    has_shipyard = true;
                    continue;
                }
                // These don't need anything to work
                ConstructableModuleId::StorageModule(_)
                | ConstructableModuleId::DockingModule(_) => continue,
            };
            // There aren't any recipes for storage
            let recipes = self.find_recipes(producers.recipes_of(&producer));
            flows.add_production(&recipes, 1, producers.speed_of(&producer, conditions));
        }

        for (id, module) in production.iter().flat_map(|x| &x.modules) {
            let recipes = self.find_recipes(module.queued_recipes.iter().map(|x| &x.recipe));
            let speed = producers.speed_of(id, conditions);
            flows.add_production(&recipes, module.amount, speed);
        }

        if has_shipyard {
            // Any ship might get designed and ordered at any time, so materials for everything that could be part of one
            // should be in stock.
            for (_, hull) in self.ship_hulls.iter() {
                flows.add_occasional_demand(&hull.required_materials);
            }
            for (_, weapon) in self.ship_weapons.iter() {
                flows.add_occasional_demand(&weapon.required_materials);
            }
        }

        for supply in workers.supplies() {
            if workforce.is_none_or(|x| !x.declined_supplies.contains(&supply.item)) {
                flows.add_supply(
                    supply.item,
                    supply.units_per_minute(),
                    supply.units_in_stock(),
                );
            }
        }

        flows.into()
    }

    fn find_recipes<'a>(
        &self,
        recipes: impl IntoIterator<Item = &'a RecipeId>,
    ) -> Vec<&RecipeData> {
        let recipes = recipes.into_iter();
        recipes.filter_map(|x| self.recipes.get(x)).collect()
    }
}
