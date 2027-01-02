//! Definitions for everything that never changes whilst playing, all of which are loaded from files on startup.

mod asteroid_data;
mod cluster_names;
mod color;
mod create_id_constants;
mod defense_module_data;
mod docking_module_data;
mod generator_upgrade_data;
mod id;
mod item_data;
mod loading;
mod manifest;
mod planet_building_data;
mod planet_climate_data;
mod price_range;
mod production_module_data;
mod recipe_data;
mod recycling_module_data;
mod serde_ids;
mod ship_hull_data;
mod ship_module_data;
mod ship_size;
mod ship_slot;
mod shipyard_module_data;
mod storage_module_data;
mod tier;

use crate::loading::DataFolders;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Res, World};
pub use cluster_names::ClusterNames;
pub use id::Id;
pub use loading::GameDataError;
pub use manifest::{Manifest, ManifestEntry};
pub use price_range::PriceRange;
pub use ship_size::ShipSize;
pub use ship_slot::{ShipSlot, ShipSlotKind, ShipSlotMount};
pub use tier::Tier;

/// Required by [create_id_constants].
#[doc(hidden)]
pub use pastey;

/// All durations within the simulation are measured in milliseconds.
pub type Milliseconds = u64;

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
#[allow(unused)]
pub use {
    asteroid_data::{
        AsteroidData, AsteroidDataId, AsteroidManifest, COBALT_ASTEROID_ID, COPPER_ASTEROID_ID,
        CRYSTAL_ASTEROID_ID, IRON_ASTEROID_ID,
    },
    defense_module_data::{DefenseModuleData, DefenseModuleId, DefenseModuleManifest, TurretSet},
    docking_module_data::{
        DOCKING_MODULE_T0_ID, DockingModuleData, DockingModuleId, DockingModuleManifest,
    },
    generator_upgrade_data::{
        GeneratorUpgradeData, GeneratorUpgradeId, GeneratorUpgradeManifest, UpgradeCostFactor,
        UpgradeEffect, UpgradeGoods, UpgradePlace,
    },
    item_data::{
        AMMUNITION_ITEM_ID, COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, ENERGY_CELL_ITEM_ID,
        GADGET_ITEM_ID, HELIUM_ITEM_ID, HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID, ItemData, ItemId,
        ItemManifest, LAB_SUPPLIES_ITEM_ID, MEAL_ITEM_ID, METHANE_ITEM_ID, REFINED_METALS_ITEM_ID,
        SILICA_ITEM_ID, TOOL_ITEM_ID, WAFER_ITEM_ID,
    },
    planet_building_data::{
        BuildingCosts, PlanetBuildingCategory, PlanetBuildingData, PlanetBuildingError,
        PlanetBuildingId, PlanetBuildingKind, PlanetBuildingManifest, SPACEPORT_ID,
    },
    planet_climate_data::{
        COLD_CLIMATE_ID, HOT_CLIMATE_ID, MOLTEN_CLIMATE_ID, MiningSpeedOverride, PlanetClimateData,
        PlanetClimateId, PlanetClimateManifest, TEMPERATE_CLIMATE_ID,
    },
    production_module_data::{
        ProductionModuleData, ProductionModuleId, ProductionModuleManifest,
        REFINED_METALS_PRODUCTION_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
        SOLAR_PANELS_MODULE_T0_ID, WAFERS_PRODUCTION_MODULE_T0_ID,
    },
    recipe_data::{
        REFINED_METALS_RECIPE_T0_ID, RecipeData, RecipeElement, RecipeId, RecipeManifest,
        SILICA_RECIPE_T0_ID, SOLAR_ENERGY_RECIPE_T0_ID, WAFERS_RECIPE_T0_ID,
    },
    recycling_module_data::{
        RECYCLING_MODULE_T1_ID, RecyclingModuleData, RecyclingModuleId, RecyclingModuleManifest,
    },
    ship_hull_data::{
        SHIP_HULL_MINER_ID, SHIP_HULL_TRANSPORT_ID, ShipHullData, ShipHullId, ShipHullManifest,
    },
    ship_module_data::{
        BayKind, CARGO_BAY_ID, CONSTRUCTION_TOOL_ID, GAS_COLLECTOR_ID, GAS_TANK_ID, GunKind,
        ORE_BAY_ID, ORE_MINING_LASER_ID, ShipModuleData, ShipModuleEffect, ShipModuleId,
        ShipModuleManifest, ShipModuleVersion, TRACTOR_BEAM_ID,
    },
    shipyard_module_data::{
        SHIPYARD_MODULE_T0_ID, ShipyardModuleData, ShipyardModuleId, ShipyardModuleManifest,
    },
    storage_module_data::{
        STORAGE_MODULE_T0_ID, StorageModuleData, StorageModuleId, StorageModuleManifest,
    },
};

/// An enum which differentiates between the various module kinds which make up a station.
#[derive(Hash, Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConstructableModuleId {
    ProductionModule(ProductionModuleId),
    ShipyardModule(ShipyardModuleId),
    StorageModule(StorageModuleId),
    DockingModule(DockingModuleId),
    DefenseModule(DefenseModuleId),
    RecyclingModule(RecyclingModuleId),
    /// Unlike everything else in here, these can only be built on planets.
    PlanetBuilding(PlanetBuildingId),
}

/// Everything that turns goods into others, both in space and on planets.
#[derive(Hash, Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProducerId {
    Module(ProductionModuleId),
    Building(PlanetBuildingId),
}

impl From<ProductionModuleId> for ProducerId {
    fn from(value: ProductionModuleId) -> Self {
        Self::Module(value)
    }
}

impl From<PlanetBuildingId> for ProducerId {
    fn from(value: PlanetBuildingId) -> Self {
        Self::Building(value)
    }
}

impl From<ProducerId> for ConstructableModuleId {
    fn from(value: ProducerId) -> Self {
        match value {
            ProducerId::Module(id) => Self::ProductionModule(id),
            ProducerId::Building(id) => Self::PlanetBuilding(id),
        }
    }
}

/// What a module is good for, no matter how advanced it is. There's at most one of each kind per [Tier].
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModuleKind {
    /// Whatever it produces.
    Production(ItemId),
    Shipyard,
    Storage,
    DockingBay,
    /// The weapon that's used by its turrets.
    Defense(ShipModuleId),
    /// Takes wrecks apart.
    Recycling,
    /// There are no better versions of these, so each of them is something else.
    PlanetBuilding(PlanetBuildingId),
}

/// All the modules of the same kind.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ModuleLine<'a> {
    pub kind: ModuleKind,
    pub name: &'a str,
    /// One for each [Tier], if there is any. There's only one version of every building, which is the first one in here.
    pub tiers: [Option<ConstructableModuleId>; Tier::ALL.len()],
}

/// A collection of all constant game data
#[allow(dead_code)]
#[derive(SystemParam)]
pub struct GameData<'w> {
    pub items: Res<'w, ItemManifest>,
    pub item_recipes: Res<'w, RecipeManifest>,
    pub production_modules: Res<'w, ProductionModuleManifest>,
    pub ship_hulls: Res<'w, ShipHullManifest>,
    pub ship_modules: Res<'w, ShipModuleManifest>,
    pub shipyard_modules: Res<'w, ShipyardModuleManifest>,
    pub storage_modules: Res<'w, StorageModuleManifest>,
    pub docking_modules: Res<'w, DockingModuleManifest>,
    pub defense_modules: Res<'w, DefenseModuleManifest>,
    pub recycling_modules: Res<'w, RecyclingModuleManifest>,
    pub asteroids: Res<'w, AsteroidManifest>,
    pub planet_buildings: Res<'w, PlanetBuildingManifest>,
    pub planet_climates: Res<'w, PlanetClimateManifest>,
    pub generator_upgrades: Res<'w, GeneratorUpgradeManifest>,
}

impl GameData<'_> {
    /// Loads all data files from the provided directory.
    /// Resources are only inserted into the world if everything is valid.
    pub fn load(directory: &Path, world: &mut World) -> Result<(), GameDataError> {
        let data = DataFolders::load(directory)?;
        data.validate()?;
        data.insert_into(world);
        Ok(())
    }
}

/// Provides access to everything that can be built by construction ships.
#[derive(SystemParam)]
pub struct ConstructableModules<'w> {
    recipes: Res<'w, RecipeManifest>,
    production_modules: Res<'w, ProductionModuleManifest>,
    shipyard_modules: Res<'w, ShipyardModuleManifest>,
    pub storage_modules: Res<'w, StorageModuleManifest>,
    pub docking_modules: Res<'w, DockingModuleManifest>,
    pub defense_modules: Res<'w, DefenseModuleManifest>,
    pub recycling_modules: Res<'w, RecyclingModuleManifest>,
    pub planet_buildings: Res<'w, PlanetBuildingManifest>,
    planet_climates: Res<'w, PlanetClimateManifest>,
}

impl ConstructableModules<'_> {
    /// Everything that can be built in space, in alphabetical order. The names don't include the [Tier].
    pub fn of_tier(&self, tier: Tier) -> Vec<(ConstructableModuleId, &str)> {
        let production = self.production_modules.iter();
        let shipyards = self.shipyard_modules.iter();
        let storage = self.storage_modules.iter();
        let docking = self.docking_modules.iter();
        let defense = self.defense_modules.iter();
        let recycling = self.recycling_modules.iter();

        let mut result: Vec<_> = production
            .map(|(id, _)| ConstructableModuleId::ProductionModule(*id))
            .chain(shipyards.map(|(id, _)| ConstructableModuleId::ShipyardModule(*id)))
            .chain(storage.map(|(id, _)| ConstructableModuleId::StorageModule(*id)))
            .chain(docking.map(|(id, _)| ConstructableModuleId::DockingModule(*id)))
            .chain(defense.map(|(id, _)| ConstructableModuleId::DefenseModule(*id)))
            .chain(recycling.map(|(id, _)| ConstructableModuleId::RecyclingModule(*id)))
            .filter_map(|id| Some((id, self.find(&id)?)))
            .filter(|(_, module)| module.tier() == Some(tier))
            .map(|(id, module)| (id, module.name()))
            .collect();
        result.sort_by_key(|(_, name)| *name);
        result
    }

    /// Everything that can be built in space, in alphabetical order.
    pub fn lines(&self) -> Vec<ModuleLine<'_>> {
        let mut result = BTreeMap::<ModuleKind, ModuleLine>::new();
        for tier in Tier::ALL {
            for (id, name) in self.of_tier(tier) {
                let Some(kind) = self.kind(&id) else {
                    continue;
                };
                let line = result.entry(kind).or_insert(ModuleLine {
                    kind,
                    name,
                    tiers: [None; Tier::ALL.len()],
                });
                line.tiers[tier as usize].get_or_insert(id);
            }
        }
        let mut result: Vec<_> = result.into_values().collect();
        result.sort_by_key(|x| x.name);
        result
    }

    /// Everything that can be built on planets, in alphabetical order. Some of it doesn't work everywhere.
    pub fn building_lines(&self) -> Vec<ModuleLine<'_>> {
        let buildings = self.planet_buildings.iter();
        let mut result: Vec<_> = buildings
            .map(|(id, building)| {
                let mut tiers = [None; Tier::ALL.len()];
                tiers[0] = Some(ConstructableModuleId::PlanetBuilding(*id));
                ModuleLine {
                    kind: ModuleKind::PlanetBuilding(*id),
                    name: &building.name,
                    tiers,
                }
            })
            .collect();
        result.sort_by_key(|x| x.name);
        result
    }

    /// None if there's no such module.
    pub fn kind(&self, id: &ConstructableModuleId) -> Option<ModuleKind> {
        Some(match id {
            ConstructableModuleId::ProductionModule(id) => {
                let module = self.production_modules.get(id)?;
                let recipe = self.recipes.get(module.available_recipes.first()?)?;
                ModuleKind::Production(recipe.output.first()?.item_id)
            }
            ConstructableModuleId::ShipyardModule(_) => ModuleKind::Shipyard,
            ConstructableModuleId::StorageModule(_) => ModuleKind::Storage,
            ConstructableModuleId::DockingModule(_) => ModuleKind::DockingBay,
            ConstructableModuleId::DefenseModule(id) => {
                ModuleKind::Defense(self.defense_modules.get(id)?.turrets.weapon)
            }
            ConstructableModuleId::RecyclingModule(_) => ModuleKind::Recycling,
            ConstructableModuleId::PlanetBuilding(id) => ModuleKind::PlanetBuilding(*id),
        })
    }

    /// Includes its [Tier], because there's usually the same module in other tiers as well.
    pub fn name(&self, id: &ConstructableModuleId) -> String {
        let module = self.find(id);
        module.map_or("[Unknown]".to_string(), |x| x.name_with_tier())
    }

    /// Whether this can only be built in sectors with a star.
    pub fn requires_star(&self, id: &ConstructableModuleId) -> bool {
        match id {
            ConstructableModuleId::ProductionModule(id) => self
                .production_modules
                .get(id)
                .is_some_and(|x| x.requires_star),
            ConstructableModuleId::PlanetBuilding(id) => (self.planet_buildings.get(id))
                .is_some_and(|x| matches!(x.kind, PlanetBuildingKind::SolarPower { .. })),
            ConstructableModuleId::ShipyardModule(_)
            | ConstructableModuleId::StorageModule(_)
            | ConstructableModuleId::DockingModule(_)
            | ConstructableModuleId::DefenseModule(_)
            | ConstructableModuleId::RecyclingModule(_) => false,
        }
    }

    /// All the materials it takes to build the provided modules, one after another.
    /// The costs are the ones of the first building, or None if this isn't about a planet.
    pub fn required_materials(
        &self,
        modules: impl IntoIterator<Item = ConstructableModuleId>,
        costs: Option<BuildingCosts>,
    ) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::new();
        for (index, module) in modules.into_iter().enumerate() {
            let costs = costs.map(|x| x.after(index as u32));
            let Some(data) = self.get_with_costs(&module, costs) else {
                continue;
            };
            for material in &data.required_materials {
                *result.entry(material.item_id).or_default() += material.amount;
            }
        }
        result
    }

    /// Same as [Self::get], but with the actual costs of buildings on a specific planet.
    pub fn get_with_costs(
        &self,
        id: &ConstructableModuleId,
        costs: Option<BuildingCosts>,
    ) -> Option<Cow<'_, ConstructableSiteData>> {
        if let ConstructableModuleId::PlanetBuilding(id) = id
            && let Some(costs) = costs
        {
            let building = self.planet_buildings.get(id)?;
            return Some(Cow::Owned(costs.of(building, &self.planet_climates)));
        }
        self.get(id).map(Cow::Borrowed)
    }

    pub fn get(&self, id: &ConstructableModuleId) -> Option<&ConstructableSiteData> {
        self.find(id).map(|x| x.get_constructable_data())
    }

    /// The turrets of defense modules and buildings. None if it's anything else.
    pub fn turrets_of(&self, id: &ConstructableModuleId) -> Option<TurretSet> {
        match id {
            ConstructableModuleId::DefenseModule(id) => {
                self.defense_modules.get(id).map(|x| x.turrets)
            }
            ConstructableModuleId::PlanetBuilding(id) => {
                match self.planet_buildings.get(id)?.kind {
                    PlanetBuildingKind::Defense { turrets } => Some(turrets),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn find(&self, id: &ConstructableModuleId) -> Option<&dyn Constructable> {
        match id {
            ConstructableModuleId::ProductionModule(id) => {
                self.production_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::ShipyardModule(id) => {
                self.shipyard_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::StorageModule(id) => {
                self.storage_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::DockingModule(id) => {
                self.docking_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::DefenseModule(id) => {
                self.defense_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::RecyclingModule(id) => {
                self.recycling_modules.get(id).map(|x| x as _)
            }
            ConstructableModuleId::PlanetBuilding(id) => {
                self.planet_buildings.get(id).map(|x| x as _)
            }
        }
    }
}

/// What all kinds of modules have in common.
pub trait Constructable {
    /// Doesn't say anything about the [Tier].
    fn name(&self) -> &str;
    /// None if there's only one version of it.
    fn tier(&self) -> Option<Tier>;
    fn get_constructable_data(&self) -> &ConstructableSiteData;

    fn name_with_tier(&self) -> String {
        match self.tier() {
            Some(tier) => format!("{} ({tier})", self.name()),
            None => self.name().to_string(),
        }
    }
}

/// Contains common data necessary for everything that can be constructed.
#[derive(Deserialize, Clone)]
#[serde(from = "RawConstructableSiteData")]
pub struct ConstructableSiteData {
    /// The amount of build power necessary to build this module.
    pub required_build_power: u32,
    /// How much progress is necessary to advance between individual steps.
    pub progress_per_step: f32,
    /// The bill of materials required to build this module
    pub required_materials: Vec<RecipeElement>,
    /// required_materials split up into multiple steps.
    pub required_materials_per_step: Vec<Vec<RecipeElement>>,
}

/// The part of [ConstructableSiteData] which cannot be derived from anything else.
#[derive(Deserialize)]
struct RawConstructableSiteData {
    required_build_power: u32,
    required_materials: Vec<RecipeElement>,
}

impl From<RawConstructableSiteData> for ConstructableSiteData {
    fn from(value: RawConstructableSiteData) -> Self {
        Self::new(value.required_build_power, value.required_materials)
    }
}

impl ConstructableSiteData {
    pub fn new(required_build_power: u32, required_materials: Vec<RecipeElement>) -> Self {
        let step_count = 10; // TODO: Dynamically set step count depending on required build power
        let required_materials_per_step = (0..step_count)
            .map(|step| {
                required_materials
                    .iter()
                    .map(|ingredient| RecipeElement {
                        item_id: ingredient.item_id,
                        // Spreads the remainder across all steps if the amount isn't divisible by the step count
                        amount: ingredient.amount * (step + 1) / step_count
                            - ingredient.amount * step / step_count,
                    })
                    .filter(|x| x.amount > 0)
                    .collect()
            })
            .collect();

        Self {
            required_build_power,
            required_materials,
            required_materials_per_step,
            progress_per_step: required_build_power as f32 / step_count as f32,
        }
    }

    /// The progress at which the materials for the provided step are getting consumed.
    /// Once the materials for all steps have been consumed, there's no need to stop anymore.
    pub fn progress_required_for_step(&self, step: usize) -> f32 {
        if step >= self.required_materials_per_step.len() {
            f32::MAX
        } else {
            self.progress_per_step * step as f32
        }
    }

    /// Returns the index of the first step whose materials haven't been consumed yet at the given progress.
    pub fn next_step_at_progress(&self, progress: f32) -> usize {
        ((progress / self.progress_per_step).ceil() as usize)
            .min(self.required_materials_per_step.len())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[test]
    fn materials_are_spread_across_all_steps_without_losing_any() {
        let data = ConstructableSiteData::new(
            1000,
            vec![RecipeElement {
                item_id: SILICA_ITEM_ID,
                amount: 42,
            }],
        );

        let total: u32 = data
            .required_materials_per_step
            .iter()
            .flatten()
            .map(|x| x.amount)
            .sum();
        assert_eq!(42, total);
    }

    #[rstest]
    #[case(0.0, 0, 0.0)]
    #[case(1.0, 1, 100.0)]
    #[case(100.0, 1, 100.0)]
    #[case(150.0, 2, 200.0)]
    #[case(900.0, 9, 900.0)]
    #[case(950.0, 10, f32::MAX)]
    fn next_step_depends_on_progress(
        #[case] progress: f32,
        #[case] expected_step: usize,
        #[case] expected_required_progress: f32,
    ) {
        let data = ConstructableSiteData::new(1000, Vec::new());
        let step = data.next_step_at_progress(progress);

        assert_eq!(expected_step, step);
        assert_eq!(
            expected_required_progress,
            data.progress_required_for_step(step)
        );
    }
}
