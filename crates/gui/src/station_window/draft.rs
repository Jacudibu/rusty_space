use crate::production_rates::{ProductionRates, speed_of_station};
use crate::station_window::WindowContext;
use common::components::{Climate, Workforce};
use common::producers::LocalConditions;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::queued_module::{QueuedModule, QueuedModuleId};
use game_data::{
    BuildingCosts, ConstructableModuleId, ModuleLine, PlanetBuildingError, PlanetBuildingId,
    PlanetClimateId,
};
use std::collections::{BTreeMap, BTreeSet};

/// Everything the changes in a [Draft] depend on.
pub struct PlanContext<'a, 'w, 's> {
    pub context: &'a WindowContext<'w, 's>,
    /// What's going to happen without the draft.
    pub base: &'a ModulePlan,
    /// How much of the repairs is done, from 0 to 1. None if there's nothing to repair.
    pub repairs: Option<f32>,
    /// Whether there's nothing in there yet.
    pub is_new: bool,
    pub sector: SectorEntity,
    /// None if this is a station in space.
    pub planet: Option<CelestialEntity>,
    pub conditions: LocalConditions,
    /// None if it doesn't exist yet, and nobody is happy over there.
    pub workforce: Option<&'a Workforce>,
}

/// What the player wants to change. Nobody else knows about it yet.
#[derive(Clone, Default)]
pub struct Draft {
    changes: ModuleChanges,
    /// Whether the player has decided about the build order.
    is_sorted: bool,
}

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
        ProductionRates::new(
            &context.game_data,
            producers,
            self.conditions,
            self.speed(),
            modules,
        )
    }

    /// The bonus for everything that's built in there.
    pub fn speed(&self) -> f32 {
        speed_of_station(&self.context.upgrades, self.sector, self.workforce)
    }
}

impl Draft {
    /// What the station is going to look like after all of these changes.
    pub fn plan(&self, context: &PlanContext) -> ModulePlan {
        let mut result = context.base.clone();
        apply(&mut result, &self.changes);
        result
    }

    pub fn set_amount(
        &mut self,
        context: &PlanContext,
        module: ConstructableModuleId,
        amount: u32,
    ) {
        let plan = self.plan(context);
        let order = build_order(&plan);
        // Whoever changes their mind gets back what's already under construction
        let additional = amount.saturating_sub(plan.amount(&module)) as usize;
        let cancelled = self.cancelled(context, |x| *x == module);
        for id in cancelled.into_iter().take(additional) {
            self.changes.cancelled.remove(&id);
        }
        self.changes.amounts.insert(module, amount);
        self.remember_build_order(context, order);
    }

    /// Doesn't change anything about the station yet, the player still has to choose a tier.
    pub fn add_row(&mut self, line: &ModuleLine) {
        for module in line.tiers.iter().flatten() {
            self.changes.amounts.entry(*module).or_insert(0);
        }
    }

    /// Whether the player has done anything with this line, even if there isn't a single module in there right now.
    pub fn has_row(&self, line: &ModuleLine) -> bool {
        let mut modules = line.tiers.iter().flatten();
        modules.any(|x| self.changes.amounts.contains_key(x))
    }

    /// Everything that's under construction, but not for much longer.
    fn cancelled(
        &self,
        context: &PlanContext,
        filter: impl Fn(&ConstructableModuleId) -> bool,
    ) -> BTreeSet<QueuedModuleId> {
        let started = context.base.build_order().iter();
        let started = started.filter(|x| x.is_started() && filter(&x.module));
        started
            .map(|x| x.id)
            .filter(|x| self.changes.cancelled.contains(x))
            .collect()
    }

    /// Forgets about all changes within this line.
    pub fn undo(&mut self, context: &PlanContext, line: &ModuleLine) {
        let mut order = build_order(&self.plan(context));
        if !self.is_sorted {
            // Whatever has been cancelled goes back to where it was
            let mut new = order;
            order = build_order(context.base);
            for module in &order {
                if let Some(index) = new.iter().position(|x| x == module) {
                    new.remove(index);
                }
            }
            order.append(&mut new);
        }
        for id in self.cancelled(context, |x| line.tiers.contains(&Some(*x))) {
            self.changes.cancelled.remove(&id);
        }
        for module in line.tiers.iter().flatten() {
            self.changes.amounts.remove(module);
        }
        self.remember_build_order(context, order);
    }

    /// Moves something inside the build order past the next one that's different, or past all of them.
    pub fn move_module(
        &mut self,
        context: &PlanContext,
        index: usize,
        direction: Direction,
        is_past_everything: bool,
    ) {
        let plan = self.plan(context);
        let mut order = build_order(&plan);
        if let Some(target) = direction.find_target(plan.build_order(), index) {
            let target = match direction {
                _ if !is_past_everything => target,
                Direction::Earlier => 0,
                Direction::Later => order.len() - 1,
            };
            let module = order.remove(index);
            order.insert(target, module);
            self.is_sorted = true;
        }
        self.changes.build_order = order;
    }

    /// Cancels exactly this one, everything else inside the build order stays where it is.
    pub fn remove_module(&mut self, context: &PlanContext, index: usize) {
        let plan = self.plan(context);
        let mut order = build_order(&plan);
        if index >= order.len() {
            return;
        }
        let module = order.remove(index);
        let queued = plan.build_order()[index];
        if queued.is_started() {
            self.changes.cancelled.insert(queued.id);
        }
        let amount = plan.amount(&module).saturating_sub(1);
        self.changes.amounts.insert(module, amount);
        self.remember_build_order(context, order);
    }

    /// Everything stays where it was before, new modules are the last ones. If there are fewer of them, the last ones
    /// are cancelled.
    fn remember_build_order(
        &mut self,
        context: &PlanContext,
        mut order: Vec<ConstructableModuleId>,
    ) {
        self.changes.build_order.clear();
        remove_missing(&mut order, &build_order(&self.plan(context)));
        self.changes.build_order = order;
        self.changes.build_order = build_order(&self.plan(context));
    }

    /// Everything that has to be sent. Leaves out what's going to happen anyway.
    pub fn changes(&self, context: &PlanContext) -> ModuleChanges {
        let amounts = self.changes.amounts.iter();
        let amounts = amounts.filter(|(id, amount)| context.base.amount(id) != **amount);
        ModuleChanges {
            amounts: amounts.map(|(id, amount)| (*id, *amount)).collect(),
            build_order: self.changes.build_order.clone(),
            cancelled: self.cancelled(context, |_| true),
        }
    }

    pub fn is_changed(&self, context: &PlanContext, line: &ModuleLine) -> bool {
        let mut modules = line.tiers.iter().flatten();
        modules.any(|x| {
            let amount = self.changes.amounts.get(x);
            amount.is_some_and(|amount| *amount != context.base.amount(x))
        })
    }

    /// One for each line, and another one if somebody has changed the order.
    pub fn amount_of_changes(&self, context: &PlanContext) -> usize {
        let lines = context.lines();
        let changed_lines = lines.iter().filter(|x| self.is_changed(context, x)).count();

        let [before, after] = [context.base, &self.plan(context)].map(build_order);
        changed_lines + usize::from(is_order_different(&before, &after))
    }
}

/// Whether anything has been moved, no matter what has been added or removed.
fn is_order_different(
    mut before: &[ConstructableModuleId],
    mut after: &[ConstructableModuleId],
) -> bool {
    // Usually, only a few of them are different
    while let ([first, rest @ ..], [other, others @ ..]) = (before, after)
        && first == other
    {
        (before, after) = (rest, others);
    }
    while let ([rest @ .., last], [others @ .., other]) = (before, after)
        && last == other
    {
        (before, after) = (rest, others);
    }

    // If nothing has been moved, everything that's in both of them can still be found in the same order
    let mut in_both = before.to_vec();
    remove_missing(&mut in_both, after);
    let mut longest = vec![0; after.len() + 1];
    for module in before {
        let mut diagonal = 0;
        for (index, other) in after.iter().enumerate() {
            let above = longest[index + 1];
            longest[index + 1] = if module == other {
                diagonal + 1
            } else {
                above.max(longest[index])
            };
            diagonal = above;
        }
    }
    longest[after.len()] < in_both.len()
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{DOCKING_MODULE_T0_ID, SHIPYARD_MODULE_T0_ID, STORAGE_MODULE_T0_ID};
    use rstest::rstest;

    #[rstest]
    #[case::nothing("", "", false)]
    #[case::same("ABA", "ABA", false)]
    #[case::added_in_between("AB", "ACB", false)]
    #[case::first_one_removed("ABA", "BA", false)]
    #[case::last_one_removed("ABA", "AB", false)]
    #[case::moved("AB", "BA", true)]
    #[case::moved_and_added("ABC", "CABA", true)]
    #[case::moved_and_removed("ABCA", "CB", true)]
    fn only_moved_modules_change_the_order(
        #[case] before: &str,
        #[case] after: &str,
        #[case] expected: bool,
    ) {
        let [before, after] = [before, after].map(|x| {
            let modules = x.chars().map(|x| match x {
                'A' => ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
                'B' => ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID),
                _ => ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID),
            });
            modules.collect::<Vec<_>>()
        });
        assert_eq!(expected, is_order_different(&before, &after));
    }
}
