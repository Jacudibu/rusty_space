use crate::components::DockingBay;
use bevy::prelude::Component;
use game_data::{
    ConstructableModuleId, ConstructableModules, DockingModuleData, DockingModuleId,
    StorageModuleData, StorageModuleId,
};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Keeps track of all modules which only improve the station itself, unlike those which are working on something.
///
/// The [Inventory](economy::Inventory) and [DockingBay] always need to match what's in here:
/// There's no storage space without storage modules, and no docking bay without docking modules.
#[derive(Component, Clone, Debug, Default)]
pub struct StationExtensions {
    /// How many modules of each kind there are.
    pub storage_modules: BTreeMap<StorageModuleId, u32>,
    /// How many modules of each kind there are.
    pub docking_modules: BTreeMap<DockingModuleId, u32>,
}

/// How many ships are able to use a [DockingBay].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DockingCapacity {
    /// How many ships may be docked at once.
    pub ships: u32,
    /// How many ships may dock or undock at the same time.
    pub simultaneous_interactions: u32,
}

impl From<DockingCapacity> for DockingBay {
    fn from(value: DockingCapacity) -> Self {
        Self::new(value.ships, value.simultaneous_interactions)
    }
}

impl StationExtensions {
    /// Adds all storage and docking modules, and ignores everything else.
    pub fn with_modules(
        mut self,
        modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> Self {
        for module in modules {
            match module {
                ConstructableModuleId::StorageModule(id) => self.add_storage_module(id),
                ConstructableModuleId::DockingModule(id) => self.add_docking_module(id),
                ConstructableModuleId::ProductionModule(_)
                | ConstructableModuleId::ShipyardModule(_) => {}
            }
        }
        self
    }

    pub fn add_storage_module(&mut self, id: StorageModuleId) {
        *self.storage_modules.entry(id).or_default() += 1;
    }

    pub fn add_docking_module(&mut self, id: DockingModuleId) {
        *self.docking_modules.entry(id).or_default() += 1;
    }

    /// Removes a single module, if there is one.
    pub fn remove_storage_module(&mut self, id: StorageModuleId) {
        remove_one(&mut self.storage_modules, id);
    }

    /// Removes a single module, if there is one.
    pub fn remove_docking_module(&mut self, id: DockingModuleId) {
        remove_one(&mut self.docking_modules, id);
    }

    pub fn amount_of_modules(&self) -> u32 {
        let storage: u32 = self.storage_modules.values().sum();
        let docking: u32 = self.docking_modules.values().sum();
        storage + docking
    }

    pub fn storage_capacity(&self, modules: &ConstructableModules) -> u32 {
        self.installed_storage_modules(modules)
            .fold(0u32, |sum, (amount, module)| {
                sum.saturating_add(module.capacity.saturating_mul(amount))
            })
    }

    /// Returns None if ships aren't able to dock at all.
    pub fn docking_capacity(&self, modules: &ConstructableModules) -> Option<DockingCapacity> {
        self.installed_docking_modules(modules)
            .map(|(amount, module)| DockingCapacity {
                ships: module.ship_capacity * amount,
                simultaneous_interactions: module.simultaneous_interactions * amount,
            })
            .reduce(|a, b| DockingCapacity {
                ships: a.ships + b.ships,
                simultaneous_interactions: a.simultaneous_interactions
                    + b.simultaneous_interactions,
            })
    }

    /// The amount and definition of every kind of storage module.
    pub fn installed_storage_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a StorageModuleData)> {
        self.storage_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.storage_modules.get(id)?)))
    }

    /// The amount and definition of every kind of docking module.
    pub fn installed_docking_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a DockingModuleData)> {
        self.docking_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.docking_modules.get(id)?)))
    }
}

fn remove_one<T: Ord>(modules: &mut BTreeMap<T, u32>, id: T) {
    if let Entry::Occupied(mut amount) = modules.entry(id) {
        *amount.get_mut() -= 1;
        if *amount.get() == 0 {
            amount.remove();
        }
    }
}
