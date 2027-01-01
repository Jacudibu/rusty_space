use crate::components::ConstructionSite;
use crate::energy_demand::ConnectedModules;
use crate::types::module_counts::{ModuleCounts, TearDownError};
use crate::types::persistent_entity_id::NextPersistentIds;
use crate::types::queued_module::{QueuedModule, QueuedModuleId};
use game_data::{ConstructableModuleId, ModuleKind, SPACEPORT_ID};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Everything somebody wants to change about the modules of a station, all at once.
///
/// It says how many modules there should be in the end, instead of how many to add or remove. That way it doesn't matter
/// if some of them are finished before this arrives.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleChanges {
    /// How many modules there should be once everything is done. All the others stay as they are.
    pub amounts: BTreeMap<ConstructableModuleId, u32>,
    /// Everything that still has to be built, one after another. The same module may be in here several times.
    /// Whatever isn't in here comes afterwards, in the same order as before.
    pub build_order: Vec<ConstructableModuleId>,
    /// Modules that are already under construction, but aren't wanted anymore. All the others are cancelled by asking for
    /// a smaller amount. That starts with the last ones, so these need to be mentioned.
    pub cancelled: BTreeSet<QueuedModuleId>,
}

impl ModuleChanges {
    pub fn is_empty(&self) -> bool {
        self.amounts.is_empty() && self.build_order.is_empty() && self.cancelled.is_empty()
    }
}

/// Which modules a station has, and which ones it's going to have once everything is done.
///
/// New modules replace old ones of the same [ModuleKind], which keep on working until all the new ones are finished.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModulePlan {
    built: ModuleCounts,
    build_order: Vec<QueuedModule>,
    /// Everything that's going to be torn down, no matter when.
    removed: BTreeMap<ConstructableModuleId, u32>,
}

impl ModulePlan {
    pub fn new(built: ModuleCounts, construction_site: Option<&ConstructionSite>) -> Self {
        let Some(site) = construction_site else {
            return Self {
                built,
                ..Default::default()
            };
        };
        Self {
            built,
            build_order: site.build_order.clone(),
            removed: site.replaced_modules.clone(),
        }
    }

    /// Everything that still has to be built.
    pub fn build_order(&self) -> &[QueuedModule] {
        &self.build_order
    }

    /// How many of them are there right now.
    pub fn built(&self, module: &ConstructableModuleId) -> u32 {
        self.built.get(module)
    }

    /// Everything that's there right now, no matter what it is.
    pub fn amount_built(&self) -> u32 {
        self.built.iter().map(|(_, amount)| amount).sum()
    }

    /// How many energy cells per minute the generator needs for everything that's there right now.
    pub fn energy_built(&self) -> u32 {
        let modules: ConnectedModules = self.built.iter().collect();
        modules.cells_per_minute()
    }

    /// Same as [Self::energy_built], but for everything the station is going to have.
    pub fn energy(&self) -> u32 {
        let modules: ConnectedModules = self.amounts().into_iter().collect();
        modules.cells_per_minute()
    }

    /// How many buildings there are on this planet right now.
    pub fn buildings(&self) -> u32 {
        self.built.buildings()
    }

    /// How many of them there are going to be.
    pub fn amount(&self, module: &ConstructableModuleId) -> u32 {
        let queued = self.build_order.iter().filter(|x| x.module == *module);
        let removed = self.removed.get(module).copied().unwrap_or(0);
        (self.built(module) + queued.count() as u32).saturating_sub(removed)
    }

    /// Everything the station is going to have, in the order of its id.
    pub fn amounts(&self) -> BTreeMap<ConstructableModuleId, u32> {
        let built = self.built.iter().map(|(id, _)| id);
        let modules = built.chain(self.build_order.iter().map(|x| x.module));
        let amounts = modules.map(|x| (x, self.amount(&x)));
        amounts.filter(|(_, amount)| *amount > 0).collect()
    }

    /// Everything that's still needed until something else has been built, and how many of them.
    pub fn replaced(
        &self,
        kind_of: impl Fn(&ConstructableModuleId) -> Option<ModuleKind>,
    ) -> BTreeMap<ConstructableModuleId, u32> {
        let removed = self.removed.iter().map(|(id, amount)| (*id, *amount));
        let is_replaced = |x: &_| is_any_queued(&self.build_order, x, &kind_of);
        removed.filter(|(id, _)| is_replaced(id)).collect()
    }

    /// Everything nobody needs to wait for, and how many of them.
    pub fn torn_down_right_away(
        &self,
        kind_of: impl Fn(&ConstructableModuleId) -> Option<ModuleKind>,
    ) -> BTreeMap<ConstructableModuleId, u32> {
        let removed = self.removed.iter().map(|(id, amount)| (*id, *amount));
        let is_replaced = |x: &_| is_any_queued(&self.build_order, x, &kind_of);
        removed.filter(|(id, _)| !is_replaced(id)).collect()
    }

    /// Whether the station would still be able to store something, and to let its ships in and out.
    /// That's not a problem if it hasn't been able to do that in the first place.
    pub fn check(&self) -> Result<(), TearDownError> {
        let amounts = self.amounts();
        let is_losing_all = |is_same_kind: fn(&ConstructableModuleId) -> bool| {
            let mut built = self.built.iter();
            built.any(|(id, _)| is_same_kind(&id)) && !amounts.keys().any(is_same_kind)
        };
        if is_losing_all(|x| matches!(x, ConstructableModuleId::StorageModule(_))) {
            Err(TearDownError::LastStorageModule)
        } else if is_losing_all(|x| matches!(x, ConstructableModuleId::DockingModule(_))) {
            Err(TearDownError::LastDockingModule)
        } else if is_losing_all(|x| *x == ConstructableModuleId::PlanetBuilding(SPACEPORT_ID)) {
            Err(TearDownError::LastSpaceport)
        } else {
            Ok(())
        }
    }

    pub fn apply(&mut self, changes: &ModuleChanges, next_ids: &mut NextPersistentIds) {
        self.build_order
            .retain(|x| !x.is_started() || !changes.cancelled.contains(&x.id));
        for (module, amount) in &changes.amounts {
            self.set_amount(*module, *amount, next_ids);
        }

        if !changes.build_order.is_empty() {
            self.sort(&changes.build_order);
        }
    }

    /// Modules of the same type never overtake each other, so those which have already been started stay ahead of all
    /// the others.
    fn sort(&mut self, order: &[ConstructableModuleId]) {
        let mut queued = BTreeMap::<ConstructableModuleId, VecDeque<usize>>::new();
        for (index, module) in self.build_order.iter().enumerate() {
            queued.entry(module.module).or_default().push_back(index);
        }

        // Some of the first ones might have been finished since somebody has asked for this
        let mut finished = BTreeMap::<ConstructableModuleId, usize>::new();
        for module in order {
            *finished.entry(*module).or_default() += 1;
        }
        for (module, amount) in &mut finished {
            *amount = amount.saturating_sub(queued.get(module).map_or(0, |x| x.len()));
        }

        // Everything that isn't mentioned is sorted by its previous position
        let mut positions = vec![(1, 0); self.build_order.len()];
        for (index, position) in positions.iter_mut().enumerate() {
            position.1 = index;
        }
        for (index, module) in order.iter().enumerate() {
            if let Some(finished) = finished.get_mut(module).filter(|x| **x > 0) {
                *finished -= 1;
            } else if let Some(next) = queued.get_mut(module).and_then(|x| x.pop_front()) {
                positions[next] = (0, index);
            }
        }
        let modules = self.build_order.iter().zip(positions);
        let mut modules: Vec<_> = modules.map(|(module, x)| (x, *module)).collect();
        modules.sort_by_key(|(position, _)| *position);
        self.build_order = modules.into_iter().map(|(_, module)| module).collect();
    }

    fn set_amount(
        &mut self,
        module: ConstructableModuleId,
        amount: u32,
        next_ids: &mut NextPersistentIds,
    ) {
        let built = self.built(&module);
        let queued = amount.saturating_sub(built);

        let mut kept = 0;
        self.build_order.retain(|x| {
            if x.module != module {
                return true;
            }
            kept += 1;
            kept <= queued
        });
        for _ in kept..queued {
            self.build_order.push(next_ids.queued_module(module));
        }

        match (built + queued).saturating_sub(amount) {
            0 => self.removed.remove(&module),
            removed => self.removed.insert(module, removed),
        };
    }
}

/// Whether there's something of the same kind that still has to be built.
pub fn is_any_queued(
    build_order: &[QueuedModule],
    module: &ConstructableModuleId,
    kind_of: impl Fn(&ConstructableModuleId) -> Option<ModuleKind>,
) -> bool {
    let kind = kind_of(module);
    build_order.iter().any(|x| kind_of(&x.module) == kind)
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{
        DOCKING_MODULE_T0_ID, ProductionModuleId, SILICA_ITEM_ID, SILICA_PRODUCTION_MODULE_T0_ID,
        STORAGE_MODULE_T0_ID, StorageModuleId,
    };
    use rstest::rstest;

    const OLD: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID);
    const NEW: ConstructableModuleId = ConstructableModuleId::ProductionModule(
        ProductionModuleId::from_name("silica_production_module_t1"),
    );
    const STORAGE: ConstructableModuleId =
        ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
    const NEW_STORAGE: ConstructableModuleId =
        ConstructableModuleId::StorageModule(StorageModuleId::from_name("storage_module_t1"));
    const DOCKING: ConstructableModuleId =
        ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    const SILICA: ModuleKind = ModuleKind::Production(SILICA_ITEM_ID);

    type Modules = &'static [(ConstructableModuleId, u32)];

    fn kind_of(module: &ConstructableModuleId) -> Option<ModuleKind> {
        Some(match module {
            ConstructableModuleId::ProductionModule(_) => SILICA,
            ConstructableModuleId::ShipyardModule(_) => ModuleKind::Shipyard,
            ConstructableModuleId::StorageModule(_) => ModuleKind::Storage,
            ConstructableModuleId::DockingModule(_) => ModuleKind::DockingBay,
            ConstructableModuleId::DefenseModule(_) | ConstructableModuleId::RecyclingModule(_) => {
                unreachable!("None of the tests uses these")
            }
            ConstructableModuleId::PlanetBuilding(id) => ModuleKind::PlanetBuilding(*id),
        })
    }

    struct TestPlan {
        plan: ModulePlan,
        next_ids: NextPersistentIds,
    }

    impl TestPlan {
        fn new(built: Modules, queued: &[ConstructableModuleId], in_progress: usize) -> Self {
            let mut next_ids = NextPersistentIds::default();
            let build_order = queued.iter().map(|x| next_ids.queued_module(*x));
            let mut build_order: Vec<_> = build_order.collect();
            for module in build_order.iter_mut().take(in_progress) {
                module.next_step = 1;
            }
            Self {
                plan: ModulePlan {
                    built: built.iter().copied().collect(),
                    build_order,
                    removed: BTreeMap::new(),
                },
                next_ids,
            }
        }

        fn change(&mut self, amounts: Modules, build_order: &[ConstructableModuleId]) {
            let changes = ModuleChanges {
                amounts: amounts.iter().copied().collect(),
                build_order: build_order.to_vec(),
                cancelled: BTreeSet::new(),
            };
            self.plan.apply(&changes, &mut self.next_ids);
        }

        fn assert(&self, queued: &[ConstructableModuleId], replaced: Modules, torn_down: Modules) {
            let build_order = self.plan.build_order().iter();
            assert_eq!(queued, build_order.map(|x| x.module).collect::<Vec<_>>());
            let expected = |x: Modules| x.iter().copied().collect::<BTreeMap<_, _>>();
            assert_eq!(expected(replaced), self.plan.replaced(kind_of));
            assert_eq!(expected(torn_down), self.plan.torn_down_right_away(kind_of));
        }
    }

    #[rstest]
    #[case::nothing(&[(OLD, 3)], &[], 0, &[], &[], &[], &[])]
    #[case::same_amount(&[(OLD, 3)], &[], 0, &[(OLD, 3)], &[], &[], &[])]
    #[case::add(&[(OLD, 3)], &[], 0, &[(OLD, 5)], &[OLD, OLD], &[], &[])]
    #[case::tear_down(&[(OLD, 3)], &[], 0, &[(OLD, 1)], &[], &[], &[(OLD, 2)])]
    #[case::replace(&[(OLD, 3)], &[], 0, &[(OLD, 0), (NEW, 1)], &[NEW], &[(OLD, 3)], &[])]
    #[case::unrelated(&[(OLD, 3)], &[], 0, &[(OLD, 0), (STORAGE, 1)], &[STORAGE], &[], &[(OLD, 3)])]
    #[case::replace_with_queued(&[(OLD, 3)], &[NEW], 0, &[(OLD, 2)], &[NEW], &[(OLD, 1)], &[])]
    #[case::cancel_some(&[(OLD, 1)], &[OLD, NEW, OLD], 0, &[(OLD, 2)], &[OLD, NEW], &[], &[])]
    #[case::cancel_all(&[(OLD, 1)], &[OLD, OLD], 0, &[(OLD, 1)], &[], &[], &[])]
    #[case::cancel_started(&[], &[OLD, OLD], 1, &[(OLD, 0)], &[], &[], &[])]
    #[case::cancel_last(&[], &[OLD, OLD], 1, &[(OLD, 1)], &[OLD], &[], &[])]
    #[case::cancel_and_tear_down(&[(OLD, 3)], &[OLD], 1, &[(OLD, 2)], &[], &[], &[(OLD, 1)])]
    #[case::add_in_progress(&[], &[OLD], 1, &[(OLD, 2)], &[OLD, OLD], &[], &[])]
    #[case::never_been_there(&[], &[], 0, &[(OLD, 0)], &[], &[], &[])]
    fn apply(
        #[case] built: Modules,
        #[case] queued: &[ConstructableModuleId],
        #[case] in_progress: usize,
        #[case] amounts: Modules,
        #[case] expected: &[ConstructableModuleId],
        #[case] replaced: Modules,
        #[case] torn_down: Modules,
    ) {
        let mut plan = TestPlan::new(built, queued, in_progress);
        plan.change(amounts, &[]);
        plan.assert(expected, replaced, torn_down);
        for (module, amount) in amounts {
            assert_eq!(*amount, plan.plan.amount(module));
        }

        // Asking for the same thing twice doesn't change anything
        let before = plan.plan.clone();
        plan.change(amounts, &[]);
        assert_eq!(before, plan.plan);
    }

    #[test]
    fn plans_can_be_changed_again() {
        let mut plan = TestPlan::new(&[(OLD, 3), (STORAGE, 1)], &[], 0);
        plan.change(&[(OLD, 0), (NEW, 2)], &[]);
        assert_eq!(
            BTreeMap::from([(NEW, 2), (STORAGE, 1)]),
            plan.plan.amounts()
        );

        plan.change(&[(OLD, 2)], &[]);
        plan.assert(&[NEW, NEW], &[(OLD, 1)], &[]);
        assert_eq!(
            BTreeMap::from([(OLD, 2), (NEW, 2), (STORAGE, 1)]),
            plan.plan.amounts()
        );

        // Nobody has to wait for the new ones anymore
        plan.change(&[(NEW, 0)], &[]);
        plan.assert(&[], &[], &[(OLD, 1)]);

        plan.change(&[(OLD, 3)], &[]);
        plan.assert(&[], &[], &[]);
    }

    #[rstest]
    #[case::nothing(&[], Ok(()))]
    #[case::one_of_them(&[(STORAGE, 1), (OLD, 0)], Ok(()))]
    #[case::replaced(&[(STORAGE, 0), (NEW_STORAGE, 1)], Ok(()))]
    #[case::last_storage(&[(STORAGE, 0)], Err(TearDownError::LastStorageModule))]
    #[case::last_docking_bay(&[(DOCKING, 0)], Err(TearDownError::LastDockingModule))]
    fn some_modules_have_to_stay(
        #[case] amounts: Modules,
        #[case] expected: Result<(), TearDownError>,
    ) {
        let mut plan = TestPlan::new(&[(STORAGE, 2), (DOCKING, 1), (OLD, 1)], &[], 0);
        plan.change(amounts, &[]);
        assert_eq!(expected, plan.plan.check());
    }

    #[test]
    fn stations_that_never_had_any_storage_do_not_need_it() {
        let mut plan = TestPlan::new(&[], &[STORAGE, DOCKING], 0);
        plan.change(&[(STORAGE, 0), (DOCKING, 0)], &[]);
        assert_eq!(Ok(()), plan.plan.check());
    }

    #[rstest]
    #[case::same_order(&[], &[STORAGE, OLD, DOCKING, OLD, NEW])]
    #[case::everything(&[NEW, OLD, STORAGE, OLD, DOCKING], &[NEW, OLD, STORAGE, OLD, DOCKING])]
    #[case::some_are_not_mentioned(&[NEW, OLD], &[NEW, OLD, STORAGE, DOCKING, OLD])]
    #[case::not_queued(&[NEW_STORAGE, DOCKING], &[DOCKING, STORAGE, OLD, OLD, NEW])]
    // There were three of them, so the first one must be done by now
    #[case::already_finished(&[OLD, NEW, OLD, DOCKING, OLD], &[NEW, OLD, DOCKING, OLD, STORAGE])]
    fn build_order(
        #[case] order: &[ConstructableModuleId],
        #[case] expected: &[ConstructableModuleId],
    ) {
        let mut plan = TestPlan::new(&[], &[STORAGE, OLD, DOCKING, OLD, NEW], 0);
        plan.change(&[], order);
        plan.assert(expected, &[], &[]);
    }

    #[test]
    fn new_modules_can_be_built_in_between() {
        let mut plan = TestPlan::new(&[(OLD, 1)], &[STORAGE, DOCKING], 0);
        plan.change(&[(OLD, 3)], &[STORAGE, OLD, DOCKING, OLD]);
        plan.assert(&[STORAGE, OLD, DOCKING, OLD], &[], &[]);
    }

    #[test]
    fn started_modules_can_be_built_later() {
        let mut plan = TestPlan::new(&[], &[OLD, OLD, STORAGE], 1);
        let started = plan.plan.build_order()[0];
        plan.change(&[], &[STORAGE, OLD, OLD]);
        plan.assert(&[STORAGE, OLD, OLD], &[], &[]);
        assert_eq!(started, plan.plan.build_order()[1]);

        // The others are cancelled first
        plan.change(&[(OLD, 1), (STORAGE, 0)], &[]);
        assert_eq!([started], plan.plan.build_order());
    }

    #[test]
    fn started_modules_can_be_cancelled() {
        let mut plan = TestPlan::new(&[], &[OLD, STORAGE, OLD], 1);
        let [started, _, other] = plan.plan.build_order() else {
            panic!("There should be three of them");
        };
        let (started, other) = (*started, *other);
        let mut changes = ModuleChanges {
            amounts: [(OLD, 1)].into(),
            build_order: vec![STORAGE, OLD],
            cancelled: [started.id].into(),
        };
        plan.plan.apply(&changes, &mut plan.next_ids);
        plan.assert(&[STORAGE, OLD], &[], &[]);
        assert_eq!(other, plan.plan.build_order()[1]);

        // Nothing else happens if it isn't there anymore
        changes.cancelled.insert(other.id);
        plan.plan.apply(&changes, &mut plan.next_ids);
        plan.assert(&[STORAGE, OLD], &[], &[]);
    }
}
