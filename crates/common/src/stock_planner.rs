use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::components::{IconImage, IconPicture, IconSign, StationExtensions, Workforce};
use crate::producers::{LocalConditions, Producers};
use crate::session_data::ShipConfigurationManifest;
use crate::types::persistent_entity_id::PersistentFactionId;
use crate::workforce_demand::WorkforceDemand;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use economy::{ItemFlows, StockPlan, StockUsage};
use game_data::{
    AMMUNITION_ITEM_ID, ConstructableModuleId, ConstructableModules, ENERGY_CELL_ITEM_ID, ItemId,
    ItemManifest, ProducerId, RecipeData, RecipeElement, RecipeId, RecipeManifest, SPACEPORT_ID,
    ShipHullManifest, ShipModuleManifest,
};
use std::collections::BTreeSet;

/// Figures out what stations need to store and trade in order to keep all their modules running, and everyone inside happy.
#[derive(SystemParam)]
pub struct StockPlanner<'w> {
    pub items: Res<'w, ItemManifest>,
    recipes: Res<'w, RecipeManifest>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
    workforce_demand: WorkforceDemand<'w>,
    modules: ConstructableModules<'w>,
    pub weapons: Res<'w, ShipModuleManifest>,
    ship_hulls: Res<'w, ShipHullManifest>,
}

impl StockPlanner<'_> {
    pub fn producers(&self) -> &Producers<'_> {
        &self.workforce_demand.producers
    }

    /// What stations look like as long as nobody has decided about it.
    /// Shows something these modules are selling, or a shipyard if there's nothing else.
    /// Whatever comes out of wrecks is random, so that's not what a station is known for.
    pub fn choose_icon(
        &self,
        modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> IconImage {
        let mut has_shipyard = false;
        let mut has_spaceport = false;
        let mut has_recycling = false;
        let modules = modules.into_iter().inspect(|x| match x {
            ConstructableModuleId::ShipyardModule(_) => has_shipyard = true,
            ConstructableModuleId::PlanetBuilding(id) => has_spaceport |= *id == SPACEPORT_ID,
            ConstructableModuleId::RecyclingModule(_) => has_recycling = true,
            _ => {}
        });
        let modules = modules.filter(|x| !matches!(x, ConstructableModuleId::RecyclingModule(_)));
        let plan = self.create_plan(
            None,
            None,
            None,
            None,
            None,
            LocalConditions::default(),
            modules,
        );
        let mut items = plan.items();
        match items.find(|(_, x)| matches!(x, StockUsage::Sell | StockUsage::SellSurplus)) {
            Some((item, _)) => IconImage::Item(item),
            None if has_shipyard => IconImage::Picture(IconPicture::Shipyard),
            None if has_recycling => IconImage::Picture(IconPicture::Recycling),
            // There are no other buildings yet
            None if has_spaceport => IconImage::Sign(IconSign::Flag),
            None => IconImage::Picture(IconPicture::Unknown),
        }
    }

    /// Creates a plan for a station with the provided modules. Without a workforce, new workers get everything they want.
    /// Without an owner, nobody knows which ships are going to be built.
    /// Use `planned_modules` to figure out what's going to happen once they have been built.
    #[allow(clippy::too_many_arguments)]
    pub fn create_plan(
        &self,
        owner: Option<PersistentFactionId>,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
        extensions: Option<&StationExtensions>,
        workforce: Option<&Workforce>,
        conditions: LocalConditions,
        planned_modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> StockPlan {
        let producers = &self.workforce_demand.producers;
        let mut flows = ItemFlows::default();
        let mut has_shipyard = shipyard.is_some_and(|x| !x.modules.is_empty());
        let mut workers = self.workforce_demand.workers_of(production, shipyard);

        // Everything that's already there and doesn't produce anything
        let mut extensions = extensions.cloned().unwrap_or_default();

        for module in planned_modules {
            self.workforce_demand.add_module(&mut workers, module, 1);
            let producer = match module {
                ConstructableModuleId::ProductionModule(id) => ProducerId::Module(id),
                ConstructableModuleId::PlanetBuilding(id) => ProducerId::Building(id),
                ConstructableModuleId::ShipyardModule(_) => {
                    has_shipyard = true;
                    continue;
                }
                ConstructableModuleId::DefenseModule(id) => {
                    extensions.add_defense_module(id);
                    continue;
                }
                ConstructableModuleId::RecyclingModule(id) => {
                    extensions.add_recycling_module(id);
                    continue;
                }
                // These don't need anything to work
                ConstructableModuleId::StorageModule(_)
                | ConstructableModuleId::DockingModule(_) => continue,
            };
            if let ProducerId::Building(id) = producer {
                extensions.add_building(id);
            }
            // There aren't any recipes for spaceports and turrets
            let recipes = self.find_recipes(producers.recipes_of(&producer));
            flows.add_production(&recipes, 1, producers.speed_of(&producer, conditions));
        }

        for (id, module) in production.iter().flat_map(|x| &x.modules) {
            let recipes = self.find_recipes(module.queued_recipes.iter().map(|x| &x.recipe));
            let speed = producers.speed_of(id, conditions);
            flows.add_production(&recipes, module.amount, speed);
        }

        if has_shipyard {
            // These might be ordered at any time, so their materials should already be in stock. There are lots of other
            // modules, but storing something for all of them would only waste space.
            let templates = owner.map(|x| self.ship_configurations.available_to(x));
            let templates = templates.into_iter().flatten().map(|(id, _)| id);
            // Somebody might have already deleted the templates of these
            let queue = shipyard.iter().flat_map(|x| &x.queue).map(|x| x.template);
            let ships: BTreeSet<_> = templates.chain(queue).collect();
            for ship in ships {
                if let Some(ship) = self.ship_configurations.get_latest(&ship) {
                    flows.add_occasional_demand(&ship.computed_stats.required_materials);
                }
            }
        }

        let guns = extensions.guns(&self.modules, &self.weapons);
        if guns.is_some_and(|x| x.need_ammunition()) {
            flows.add_occasional_demand(&[RecipeElement {
                item_id: AMMUNITION_ITEM_ID,
                amount: 1,
            }]);
        }

        for (amount, module) in extensions.installed_recycling_modules(&self.modules) {
            let recipe = RecipeData {
                name: module.name.clone(),
                duration: module.duration,
                input: vec![RecipeElement {
                    item_id: ENERGY_CELL_ITEM_ID,
                    amount: module.energy_cells,
                }],
                output: Vec::new(),
            };
            flows.add_production(&[&recipe], amount, 100);
        }
        if !extensions.recycling_modules.is_empty() {
            for item in self.parts_of_ships() {
                flows.add_byproduct(item);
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

    /// Everything that might come out of a wreck, apart from its cargo.
    fn parts_of_ships(&self) -> impl Iterator<Item = ItemId> {
        let hulls = self
            .ship_hulls
            .iter()
            .flat_map(|(_, x)| &x.required_materials);
        let modules = self.weapons.iter().flat_map(|(_, x)| x.sizes.values());
        let modules = modules.flat_map(|x| &x.required_materials);
        hulls.chain(modules).map(|x| x.item_id)
    }

    fn find_recipes<'a>(
        &self,
        recipes: impl IntoIterator<Item = &'a RecipeId>,
    ) -> Vec<&RecipeData> {
        let recipes = recipes.into_iter();
        recipes.filter_map(|x| self.recipes.get(x)).collect()
    }
}
