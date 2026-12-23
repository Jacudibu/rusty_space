use crate::components::DockingBay;
use crate::constants;
use bevy::prelude::Component;
use game_data::{
    ConstructableModuleId, ConstructableModules, DockingModuleData, DockingModuleId,
    StorageModuleData, StorageModuleId,
};
use std::collections::BTreeMap;

/// Keeps track of all modules which only improve the station itself, unlike those which are working on something.
///
/// The [Inventory](economy::Inventory) and [DockingBay] always need to match what's in here.
#[derive(Component, Clone, Debug, Default)]
pub struct StationExtensions {
    /// The storage space of the station without any modules.
    pub base_storage_capacity: u32,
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
    pub fn new(base_storage_capacity: u32) -> Self {
        Self {
            base_storage_capacity,
            ..Default::default()
        }
    }

    /// Adds all storage and docking modules, and ignores everything else.
    pub fn with_modules(mut self, modules: &[ConstructableModuleId]) -> Self {
        for module in modules {
            match module {
                ConstructableModuleId::StorageModule(id) => self.add_storage_module(*id),
                ConstructableModuleId::DockingModule(id) => self.add_docking_module(*id),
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

    pub fn storage_capacity(&self, modules: &ConstructableModules) -> u32 {
        self.installed_storage_modules(modules)
            .fold(self.base_storage_capacity, |sum, (amount, module)| {
                sum.saturating_add(module.capacity.saturating_mul(amount))
            })
    }

    pub fn docking_capacity(&self, modules: &ConstructableModules) -> DockingCapacity {
        let base = DockingCapacity {
            ships: constants::STATION_SHIP_CAPACITY,
            simultaneous_interactions: constants::SIMULTANEOUS_STATION_INTERACTIONS,
        };

        self.installed_docking_modules(modules)
            .fold(base, |sum, (amount, module)| DockingCapacity {
                ships: sum.ships + module.ship_capacity * amount,
                simultaneous_interactions: sum.simultaneous_interactions
                    + module.simultaneous_interactions * amount,
            })
    }

    /// The amount and definition of every kind of storage module.
    pub fn installed_storage_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a StorageModuleData)> {
        self.storage_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.storage_modules.get_by_ref(id)?)))
    }

    /// The amount and definition of every kind of docking module.
    pub fn installed_docking_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a DockingModuleData)> {
        self.docking_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.docking_modules.get_by_ref(id)?)))
    }
}
