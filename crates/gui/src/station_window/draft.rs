use crate::station_window::WindowContext;
use crate::station_window::production_rates::ProductionRates;
use common::components::Climate;
use common::producers::LocalConditions;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::NextPersistentIds;
use game_data::{
    BuildingCosts, ConstructableModuleId, ConstructableModules, ModuleKind, ModuleLine,
    PlanetBuildingError, PlanetBuildingId, PlanetClimateId,
};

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
    /// How much of the first element inside the build order is already done, from 0 to 1.
    pub progress: f32,
}

/// What the player wants to change. Nobody else knows about it yet.
#[derive(Clone, Default)]
pub struct Draft(ModuleChanges);

/// The simulation chooses other ids for new modules, so they are only valid in here.
pub fn apply(plan: &mut ModulePlan, changes: &ModuleChanges, modules: &ConstructableModules) {
    let mut next_ids = NextPersistentIds::default();
    plan.apply(changes, |x| modules.kind(x), &mut next_ids);
}

/// Everything that still has to be built, without repeating anything.
pub fn build_order(plan: &ModulePlan, modules: &ConstructableModules) -> Vec<ModuleKind> {
    let mut result = Vec::new();
    for module in plan.build_order() {
        if let Some(kind) = modules.kind(&module.module)
            && !result.contains(&kind)
        {
            result.push(kind);
        }
    }
    result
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
        apply(&mut result, &self.0, &context.context.modules);
        result
    }

    pub fn set_amount(
        &mut self,
        context: &PlanContext,
        module: ConstructableModuleId,
        amount: u32,
    ) {
        self.0.amounts.insert(module, amount);
        self.remember_build_order(context);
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
        for module in line.tiers.iter().flatten() {
            self.0.amounts.remove(module);
        }
        self.remember_build_order(context);
    }

    /// Changes places with whatever is built right before that.
    pub fn move_forward(&mut self, context: &PlanContext, kind: ModuleKind) {
        let mut order = build_order(&self.plan(context), &context.context.modules);
        if let Some(index) = order.iter().position(|x| *x == kind).filter(|x| *x > 0) {
            order.swap(index, index - 1);
        }
        self.0.build_order = order;
    }

    /// Modules of the same kind should stay together, even if some of them are added later on.
    fn remember_build_order(&mut self, context: &PlanContext) {
        self.0.build_order = build_order(&self.plan(context), &context.context.modules);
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
        let modules = &context.context.modules;
        let lines = context.lines();
        let changed_lines = lines.iter().filter(|x| self.is_changed(context, x)).count();

        let [mut before, mut after] =
            [context.base, &self.plan(context)].map(|x| build_order(x, modules));
        before.retain(|x| after.contains(x));
        after.retain(|x| before.contains(x));
        changed_lines + usize::from(before != after)
    }
}
