use bevy::log::error;
use game_data::{BuildingCosts, ConstructableModuleId, ConstructableModules, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies a single entry of a build order, no matter where it is or how many modules of the same kind there are.
///
/// Positions change whenever a module is finished. Players are always a bit behind the simulation, so whatever they want
/// to do with a module needs to refer to this id. It's the same idea as a [TaskId](crate::types::task_id::TaskId).
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueuedModuleId(pub(crate) u64);

pub(crate) static NEXT_QUEUED_MODULE_ID: AtomicU64 = AtomicU64::new(0);

impl QueuedModuleId {
    /// Only meant to be used whilst building a new universe.
    /// Use [NextPersistentIds] for everything that's created whilst the simulation is running.
    ///
    /// [NextPersistentIds]: crate::types::persistent_entity_id::NextPersistentIds
    pub fn next() -> Self {
        Self(NEXT_QUEUED_MODULE_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// A single entry of a build order.
///
/// Each of them remembers how far it is, so something else may be built in between.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct QueuedModule {
    pub id: QueuedModuleId,
    pub module: ConstructableModuleId,
    /// The total amount of build power that has already been applied.
    pub progress: f32,
    /// Which materials are going to be consumed next.
    pub next_step: usize,
}

impl QueuedModule {
    pub fn new(id: QueuedModuleId, module: ConstructableModuleId) -> Self {
        Self {
            id,
            module,
            progress: 0.0,
            next_step: 0,
        }
    }

    /// Whether it has already consumed some materials, which are lost if somebody cancels it.
    pub fn is_started(&self) -> bool {
        self.next_step > 0
    }
}

/// Everything that's still required to finish these modules, one after another.
/// The costs are the ones of the first building, or None if this isn't about a planet.
pub fn remaining_materials(
    build_order: &[QueuedModule],
    costs: Option<BuildingCosts>,
    modules: &ConstructableModules,
) -> BTreeMap<ItemId, u32> {
    let mut result = BTreeMap::new();
    for (index, queued) in build_order.iter().enumerate() {
        let costs = costs.map(|x| x.after(index as u32));
        let Some(module) = modules.get_with_costs(&queued.module, costs) else {
            error!("Unable to find module data for {queued:?}!");
            continue;
        };
        let steps = module.required_materials_per_step.iter();
        for material in steps.skip(queued.next_step).flatten() {
            *result.entry(material.item_id).or_default() += material.amount;
        }
    }
    result
}
