use crate::components::{DockingBay, Guns};
use crate::session_data::ship_configs::GunStats;
use bevy::prelude::Component;
use game_data::{
    ConstructableModuleId, ConstructableModules, DefenseModuleData, DefenseModuleId,
    DockingModuleData, DockingModuleId, PlanetBuildingData, PlanetBuildingId, PlanetBuildingKind,
    RecyclingModuleData, RecyclingModuleId, SPACEPORT_ID, ShipModuleId, ShipModuleManifest,
    ShipSize, StorageModuleData, StorageModuleId, TurretSet,
};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Keeps track of all modules which only improve the station itself, unlike those which are working on something.
///
/// The [Inventory](economy::Inventory) and [DockingBay] always need to match what's in here:
/// There's no storage space without storage modules, and no docking bay without docking modules. Spaceports count as both.
/// The same goes for [Guns] and everything with turrets.
#[derive(Component, Clone, Debug, Default)]
pub struct StationExtensions {
    /// How many modules of each kind there are.
    pub storage_modules: BTreeMap<StorageModuleId, u32>,
    /// How many modules of each kind there are.
    pub docking_modules: BTreeMap<DockingModuleId, u32>,
    /// How many modules of each kind there are.
    pub defense_modules: BTreeMap<DefenseModuleId, u32>,
    /// How many modules of each kind there are. What they are working on is part of the [WreckRecycling](super::WreckRecycling).
    pub recycling_modules: BTreeMap<RecyclingModuleId, u32>,
    /// How many buildings there are that don't produce anything. Always empty for everything that isn't on a planet.
    /// All other buildings are part of the [ProductionFacility](super::production_facility::ProductionFacility).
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
    /// Colonies always have at least one of them, as soon as they are finished.
    pub fn has_spaceport(&self) -> bool {
        self.buildings.contains_key(&SPACEPORT_ID)
    }

    /// Adds all storage, docking, defense and recycling modules, and ignores everything else.
    pub fn with_modules(
        mut self,
        modules: impl IntoIterator<Item = ConstructableModuleId>,
    ) -> Self {
        for module in modules {
            match module {
                ConstructableModuleId::StorageModule(id) => self.add_storage_module(id),
                ConstructableModuleId::DockingModule(id) => self.add_docking_module(id),
                ConstructableModuleId::DefenseModule(id) => self.add_defense_module(id),
                ConstructableModuleId::RecyclingModule(id) => self.add_recycling_module(id),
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

    pub fn add_defense_module(&mut self, id: DefenseModuleId) {
        *self.defense_modules.entry(id).or_default() += 1;
    }

    pub fn add_recycling_module(&mut self, id: RecyclingModuleId) {
        *self.recycling_modules.entry(id).or_default() += 1;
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

    /// Removes a single module, if there is one.
    pub fn remove_defense_module(&mut self, id: DefenseModuleId) {
        remove_one(&mut self.defense_modules, id);
    }

    /// Removes a single module, if there is one.
    pub fn remove_recycling_module(&mut self, id: RecyclingModuleId) {
        remove_one(&mut self.recycling_modules, id);
    }

    /// Removes a single building, if there is one.
    pub fn remove_building(&mut self, id: PlanetBuildingId) {
        remove_one(&mut self.buildings, id);
    }

    /// Everything the turrets are able to shoot with, always in the same order. None if there aren't any.
    pub fn guns(
        &self,
        modules: &ConstructableModules,
        weapons: &ShipModuleManifest,
    ) -> Option<Guns> {
        let of_modules = self.installed_defense_modules(modules);
        let of_modules = of_modules.map(|(amount, module)| (amount, module.turrets));
        let of_buildings = self.installed_buildings(modules);
        let of_buildings = of_buildings.filter_map(|(amount, building)| match building.kind {
            PlanetBuildingKind::Defense { turrets } => Some((amount, turrets)),
            _ => None,
        });

        let mut turrets = BTreeMap::<(ShipModuleId, ShipSize), u32>::new();
        for (modules, set) in of_modules.chain(of_buildings) {
            let TurretSet { weapon, .. } = set;
            for (size, amount) in set.amounts() {
                *turrets.entry((weapon, size)).or_default() += amount * modules;
            }
        }
        let guns = turrets.into_iter().filter_map(|((weapon, size), amount)| {
            let version = weapons.get(&weapon)?.sizes.get(&size)?;
            let gun = GunStats::of_turret(size, version)?;
            Some(std::iter::repeat_n(gun, amount as usize))
        });
        let guns = guns.flatten().enumerate();
        let guns: Vec<_> = guns.map(|(slot, gun)| GunStats { slot, ..gun }).collect();
        Guns::new(&guns)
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

    /// The amount and definition of every kind of defense module.
    pub fn installed_defense_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a DefenseModuleData)> {
        self.defense_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.defense_modules.get(id)?)))
    }

    /// The amount and definition of every kind of recycling module.
    pub fn installed_recycling_modules<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> impl Iterator<Item = (u32, &'a RecyclingModuleData)> {
        self.recycling_modules
            .iter()
            .filter_map(|(id, amount)| Some((*amount, modules.recycling_modules.get(id)?)))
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
