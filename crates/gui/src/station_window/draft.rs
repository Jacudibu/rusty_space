use crate::station_window::WindowContext;
use crate::station_window::production_rates::ProductionRates;
use common::components::Climate;
use common::producers::LocalConditions;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::queued_module::QueuedModule;
use game_data::{
    BuildingCosts, ConstructableModuleId, ModuleLine, PlanetBuildingError, PlanetBuildingId,
    PlanetClimateId,
};
use std::collections::BTreeMap;

/// Everything the changes in a [Draft] depend on.
pub struct PlanContext<'a, 'w, 's> {
    pub context: &'a WindowContext<'w, 's>,
    /// What's going to happen without the draft.
    pub base: &'a ModulePlan,
    /// Whether there's nothing in there yet.
    pub is_new: bool,
    pub sector: SectorEntity,
    /// None if this is a station in space.
    pub planet: Option<CelestialEntity>,
    pub conditions: LocalConditions,
}

/// What the player wants to change. Nobody else knows about it yet.
#[derive(Clone, Default)]
pub struct Draft(ModuleChanges);

/// The simulation chooses other ids for new modules, so they are only valid in here.
pub fn apply(plan: &mut ModulePlan, changes: &ModuleChanges) {
    let mut next_ids = NextPersistentIds::default();
    plan.apply(changes, &mut next_ids);
}

/// Everything that still has to be built, one after another.
fn build_order(plan: &ModulePlan) -> Vec<ConstructableModuleId> {
    plan.build_order().iter().map(|x| x.module).collect()
}

/// Forgets about the last modules within an order if there are fewer of them in the other one.
fn remove_missing(order: &mut Vec<ConstructableModuleId>, other: &[ConstructableModuleId]) {
    let mut remaining = BTreeMap::<ConstructableModuleId, usize>::new();
    for module in other {
        *remaining.entry(*module).or_default() += 1;
    }
    order.retain(|x| match remaining.get_mut(x) {
        Some(amount) if *amount > 0 => {
            *amount -= 1;
            true
        }
        _ => false,
    });
}

/// Where something inside a build order can be moved to.
#[derive(Copy, Clone)]
pub enum Direction {
    Earlier,
    Later,
}

impl Direction {
    /// Changing places with another one of the same type wouldn't change anything, so those are skipped.
    pub fn find_target(self, build_order: &[QueuedModule], index: usize) -> Option<usize> {
        let module = build_order.get(index)?.module;
        let is_different = |x: &usize| build_order[*x].module != module;
        match self {
            Self::Earlier => (0..index).rev().find(is_different),
            Self::Later => (index + 1..build_order.len()).find(is_different),
        }
    }
}

impl PlanContext<'_, '_, '_> {
    /// Everything that could be built over here, and a couple of buildings which only work on other planets.
    pub fn lines(&self) -> Vec<ModuleLine<'_>> {
        let modules = &self.context.modules;
        match self.planet {
            Some(_) => modules.building_lines(),
            None => modules.lines(),
        }
    }

    /// Why this doesn't work over here.
    pub fn check(&self, module: &ConstructableModuleId) -> Result<(), String> {
        if let ConstructableModuleId::PlanetBuilding(id) = module
            && let Some(planet) = self.planet
            && let Err(error) = self.context.requirements.check_planet(id, planet)
        {
            return Err(match error {
                PlanetBuildingError::WrongClimate => self.describe_climates(id),
                PlanetBuildingError::MissingOre => "None of it on this planet".to_string(),
            });
        }
        if !self.context.requirements.are_met(module, self.sector) {
            return Err("Only works in sectors with a star".to_string());
        }
        Ok(())
    }

    fn describe_climates(&self, building: &PlanetBuildingId) -> String {
        let building = self.context.game_data.planet_buildings.get(building);
        let climates = building.into_iter().flat_map(|x| &x.climates);
        let climates = climates.filter_map(|x| Climate::ALL.into_iter().find(|y| y.id() == *x));
        let names: Vec<_> = climates.map(|x| x.kind_of_planet()).collect();
        format!("Only on {} planets", names.join(" and "))
    }

    /// How expensive the next building is going to be if there already are that many. None if this isn't on a planet.
    pub fn costs_after(&self, existing_buildings: u32) -> Option<BuildingCosts> {
        self.conditions
            .climate
            .filter(|_| self.planet.is_some())
            .map(|climate: PlanetClimateId| BuildingCosts {
                climate,
                existing_buildings,
            })
    }

    /// What these modules are doing over there.
    pub fn rates(
        &self,
        modules: impl IntoIterator<Item = (ConstructableModuleId, u32)>,
    ) -> ProductionRates {
        let context = self.context;
        let producers = context.stock_planner.producers();
        ProductionRates::new(&context.game_data, producers, self.conditions, modules)
    }
}

impl Draft {
    /// What the station is going to look like after all of these changes.
    pub fn plan(&self, context: &PlanContext) -> ModulePlan {
        let mut result = context.base.clone();
        apply(&mut result, &self.0);
        result
    }

    pub fn set_amount(
        &mut self,
        context: &PlanContext,
        module: ConstructableModuleId,
        amount: u32,
    ) {
        let order = build_order(&self.plan(context));
        self.0.amounts.insert(module, amount);
        self.remember_build_order(context, order);
    }

    /// Doesn't change anything about the station yet, the player still has to choose a tier.
    pub fn add_row(&mut self, line: &ModuleLine) {
        for module in line.tiers.iter().flatten() {
            self.0.amounts.entry(*module).or_insert(0);
        }
    }

    /// Whether the player has done anything with this line, even if there isn't a single module in there right now.
    pub fn has_row(&self, line: &ModuleLine) -> bool {
        let mut modules = line.tiers.iter().flatten();
        modules.any(|x| self.0.amounts.contains_key(x))
    }

    /// Forgets about all changes within this line.
    pub fn undo(&mut self, context: &PlanContext, line: &ModuleLine) {
        let order = build_order(&self.plan(context));
        for module in line.tiers.iter().flatten() {
            self.0.amounts.remove(module);
        }
        self.remember_build_order(context, order);
    }

    /// Moves something inside the build order past the next one that's different.
    pub fn move_module(&mut self, context: &PlanContext, index: usize, direction: Direction) {
        let plan = self.plan(context);
        let mut order = build_order(&plan);
        if let Some(target) = direction.find_target(plan.build_order(), index) {
            let module = order.remove(index);
            order.insert(target, module);
        }
        self.0.build_order = order;
    }

    /// Cancels exactly this one, everything else inside the build order stays where it is.
    pub fn remove_module(&mut self, context: &PlanContext, index: usize) {
        let plan = self.plan(context);
        let mut order = build_order(&plan);
        if index >= order.len() {
            return;
        }
        let module = order.remove(index);
        let amount = plan.amount(&module).saturating_sub(1);
        self.0.amounts.insert(module, amount);
        self.remember_build_order(context, order);
    }

    /// Everything stays where it was before, new modules are the last ones. If there are fewer of them, the last ones
    /// are cancelled.
    fn remember_build_order(
        &mut self,
        context: &PlanContext,
        mut order: Vec<ConstructableModuleId>,
    ) {
        self.0.build_order.clear();
        remove_missing(&mut order, &build_order(&self.plan(context)));
        self.0.build_order = order;
        self.0.build_order = build_order(&self.plan(context));
    }

    /// Everything that has to be sent. Leaves out what's going to happen anyway.
    pub fn changes(&self, context: &PlanContext) -> ModuleChanges {
        let amounts = self.0.amounts.iter();
        let amounts = amounts.filter(|(id, amount)| context.base.amount(id) != **amount);
        ModuleChanges {
            amounts: amounts.map(|(id, amount)| (*id, *amount)).collect(),
            build_order: self.0.build_order.clone(),
        }
    }

    pub fn is_changed(&self, context: &PlanContext, line: &ModuleLine) -> bool {
        let mut modules = line.tiers.iter().flatten();
        modules.any(|x| {
            let amount = self.0.amounts.get(x);
            amount.is_some_and(|amount| *amount != context.base.amount(x))
        })
    }

    /// One for each line, and another one if somebody has changed the order.
    pub fn amount_of_changes(&self, context: &PlanContext) -> usize {
        let lines = context.lines();
        let changed_lines = lines.iter().filter(|x| self.is_changed(context, x)).count();

        let [mut before, mut after] = [context.base, &self.plan(context)].map(build_order);
        remove_missing(&mut before, &after);
        remove_missing(&mut after, &before);
        changed_lines + usize::from(before != after)
    }
}
