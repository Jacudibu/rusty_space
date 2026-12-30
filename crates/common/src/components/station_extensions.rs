use crate::components::DockingBay;
use crate::constants::{ENERGY_CELLS_PER_LAUNCH, LAUNCHES_IN_RESERVE};
use bevy::prelude::Component;
use economy::Inventory;
use game_data::{
    ConstructableModuleId, ConstructableModules, DockingModuleData, DockingModuleId,
    ENERGY_CELL_ITEM_ID, PlanetBuildingData, PlanetBuildingId, PlanetBuildingKind, SPACEPORT_ID,
    StorageModuleData, StorageModuleId,
};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Keeps track of all modules which only improve the station itself, unlike those which are working on something.
///
/// The [Inventory](economy::Inventory) and [DockingBay] always need to match what's in here:
/// There's no storage space without storage modules, and no docking bay without docking modules. Spaceports count as both.
#[derive(Component, Clone, Debug, Default)]
pub struct StationExtensions {
    /// How many modules of each kind there are.
    pub storage_modules: BTreeMap<StorageModuleId, u32>,
    /// How many modules of each kind there are.
    pub docking_modules: BTreeMap<DockingModuleId, u32>,
    /// How many spaceports and storage buildings there are. Always empty for everything that isn't on a planet.
    /// Everything that produces something is part of the [ProductionFacility](super::production_facility::ProductionFacility),
    /// and spaceports are in both of them.
    pub buildings: BTreeMap<PlanetBuildingId, u32>,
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
                | ConstructableModuleId::PlanetBuilding(_)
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

    pub fn add_building(&mut self, id: PlanetBuildingId) {
        *self.buildings.entry(id).or_default() += 1;
    }

    /// Removes a single module, if there is one.
    pub fn remove_storage_module(&mut self, id: StorageModuleId) {
        remove_one(&mut self.storage_modules, id);
    }

    /// Removes a single module, if there is one.
    pub fn remove_docking_module(&mut self, id: DockingModuleId) {
        remove_one(&mut self.docking_modules, id);
    }

    /// Removes a single building, if there is one.
    pub fn remove_building(&mut self, id: PlanetBuildingId) {
        remove_one(&mut self.buildings, id);
    }

    /// Doesn't include any buildings, because those aren't connected to the generator of the sector.
    pub fn amount_of_modules(&self) -> u32 {
        let storage: u32 = self.storage_modules.values().sum();
        let docking: u32 = self.docking_modules.values().sum();
        storage + docking
    }

    pub fn storage_capacity(&self, modules: &ConstructableModules) -> u32 {
        let storage = self.installed_storage_modules(modules);
        let storage = storage.map(|(amount, module)| (amount, module.capacity));
        let buildings = self.installed_buildings(modules);
        let buildings = buildings.filter_map(|(amount, building)| match building.kind {
            PlanetBuildingKind::Spaceport { capacity, .. }
            | PlanetBuildingKind::Storage { capacity } => Some((amount, capacity)),
            _ => None,
        });
        storage
            .chain(buildings)
            .fold(0u32, |sum, (amount, capacity)| {
                sum.saturating_add(capacity.saturating_mul(amount))
            })
    }

    /// Whether launching from here costs any energy cells. Nobody gets stuck in a colony that isn't finished yet.
    pub fn has_spaceport(&self) -> bool {
        self.buildings.contains_key(&SPACEPORT_ID)
    }

    /// Needs to be called whenever there are more or fewer of them.
    pub fn update_inventory(&self, inventory: &mut Inventory, modules: &ConstructableModules) {
        inventory.set_capacity(self.storage_capacity(modules));
        if let Some(spaceports) = self.buildings.get(&SPACEPORT_ID) {
            let reserve = spaceports * LAUNCHES_IN_RESERVE * ENERGY_CELLS_PER_LAUNCH;
            inventory.set_reserve(ENERGY_CELL_ITEM_ID, reserve);
        }
    }

    /// Returns None if ships aren't able to dock at all.
    pub fn docking_capacity(&self, modules: &ConstructableModules) -> Option<DockingCapacity> {
        let docks = self.installed_docking_modules(modules);
        let docks = docks.map(|(amount, module)| DockingCapacity {
            ships: module.ship_capacity * amount,
            simultaneous_interactions: module.simultaneous_interactions * amount,
        });
        let spaceports = self.installed_buildings(modules);
        let spaceports = spaceports.filter_map(|(amount, building)| match building.kind {
            PlanetBuildingKind::Spaceport {
                ship_capacity,
                simultaneous_interactions,
                ..
            } => Some(DockingCapacity {
                ships: ship_capacity * amount,
                simultaneous_interactions: simultaneous_interactions * amount,
            }),
            _ => None,
        });
        docks.chain(spaceports).reduce(|a, b| DockingCapacity {
            ships: a.ships + b.ships,
            simultaneous_interactions: a.simultaneous_interactions + b.simultaneous_interactions,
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

    /// The amount and definition of every kind of building.
    pub fn installed_buildings<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a PlanetBuildingData)> {
        self.buildings
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.planet_buildings.get(id)?)))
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
