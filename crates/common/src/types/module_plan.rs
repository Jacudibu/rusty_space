use crate::components::ConstructionSite;
use crate::types::module_counts::{ModuleCounts, TearDownError};
use crate::types::persistent_entity_id::NextPersistentIds;
use crate::types::queued_module::QueuedModule;
use game_data::{ConstructableModuleId, ModuleKind, SPACEPORT_ID};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Everything somebody wants to change about the modules of a station, all at once.
///
/// It says how many modules there should be in the end, instead of how many to add or remove. That way it doesn't matter
/// if some of them are finished before this arrives.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleChanges {
    /// How many modules there should be once everything is done. All the others stay as they are.
    pub amounts: BTreeMap<ConstructableModuleId, u32>,
    /// What gets built first. Everything that isn't in here comes afterwards, in the same order as before.
    pub build_order: Vec<ModuleKind>,
}

impl ModuleChanges {
    pub fn is_empty(&self) -> bool {
        self.amounts.is_empty() && self.build_order.is_empty()
    }
}

/// Which modules a station has, and which ones it's going to have once everything is done.
///
/// New modules replace old ones of the same [ModuleKind], which keep on working until all the new ones are finished.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModulePlan {
    built: ModuleCounts,
    build_order: Vec<QueuedModule>,
    /// It's too late to change anything about the first few modules within the build order.
    modules_in_progress: usize,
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
            modules_in_progress: site.modules_in_progress(),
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

    /// How many buildings there are on this planet right now.
    pub fn buildings(&self) -> u32 {
        self.built.buildings()
    }

    pub fn modules_in_progress(&self) -> usize {
        self.modules_in_progress
    }

    /// How many of them have already used up some of their materials, so they are going to be finished no matter what.
    pub fn in_progress(&self, module: &ConstructableModuleId) -> u32 {
        let in_progress = self.build_order.iter().take(self.modules_in_progress);
        in_progress.filter(|x| x.module == *module).count() as u32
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

    pub fn apply(
        &mut self,
        changes: &ModuleChanges,
        kind_of: impl Fn(&ConstructableModuleId) -> Option<ModuleKind>,
        next_ids: &mut NextPersistentIds,
    ) {
        for (module, amount) in &changes.amounts {
            self.set_amount(*module, *amount, next_ids);
        }

        if !changes.build_order.is_empty() {
            let queued = self.build_order.get_mut(self.modules_in_progress..);
            queued.unwrap_or_default().sort_by_cached_key(|x| {
                let kind = kind_of(&x.module);
                let mut kinds = changes.build_order.iter();
                kinds
                    .position(|x| Some(*x) == kind)
                    .unwrap_or(changes.build_order.len())
            });
        }
    }

    fn set_amount(
        &mut self,
        module: ConstructableModuleId,
        amount: u32,
        next_ids: &mut NextPersistentIds,
    ) {
        let built = self.built(&module);
        let queued = amount.saturating_sub(built).max(self.in_progress(&module));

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
            let build_order = queued.iter().map(|x| next_ids.queued_module(*x)).collect();
            Self {
                plan: ModulePlan {
                    built: built.iter().copied().collect(),
                    build_order,
                    modules_in_progress: in_progress,
                    removed: BTreeMap::new(),
                },
                next_ids,
            }
        }

        fn change(&mut self, amounts: Modules, build_order: &[ModuleKind]) {
            let changes = ModuleChanges {
                amounts: amounts.iter().copied().collect(),
                build_order: build_order.to_vec(),
            };
            self.plan.apply(&changes, kind_of, &mut self.next_ids);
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
    #[case::keep_in_progress(&[], &[OLD, OLD], 1, &[(OLD, 0)], &[OLD], &[(OLD, 1)], &[])]
    #[case::finish_first(&[(OLD, 3)], &[OLD], 1, &[(OLD, 2)], &[OLD], &[(OLD, 2)], &[])]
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
    #[case::all(0, &[ModuleKind::DockingBay, SILICA], &[DOCKING, OLD, NEW, STORAGE, NEW_STORAGE])]
    #[case::in_progress(1, &[ModuleKind::DockingBay, SILICA], &[STORAGE, DOCKING, OLD, NEW, NEW_STORAGE])]
    #[case::not_queued(0, &[ModuleKind::Shipyard], &[STORAGE, OLD, DOCKING, NEW, NEW_STORAGE])]
    #[case::same_order(0, &[], &[STORAGE, OLD, DOCKING, NEW, NEW_STORAGE])]
    fn build_order(
        #[case] in_progress: usize,
        #[case] order: &[ModuleKind],
        #[case] expected: &[ConstructableModuleId],
    ) {
        let queued = [STORAGE, OLD, DOCKING, NEW, NEW_STORAGE];
        let mut plan = TestPlan::new(&[], &queued, in_progress);
        plan.change(&[], order);
        plan.assert(expected, &[], &[]);
    }
}
