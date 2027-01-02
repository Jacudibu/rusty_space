use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::components::{
    Generator, GeneratorUpgrades, InstalledUpgrade, SectorContents, Station, StationExtensions,
};
use crate::constants::{
    DEFENSE_MODULES_PER_NORMAL_MODULE, ENERGY_CELLS_PER_MODULE_AND_MINUTE,
    ENERGY_CELLS_PER_SECTOR_AND_MINUTE, GENERATOR_STORAGE_IN_MINUTES, MILLISECONDS_PER_MINUTE,
};
use crate::simulation_time::Milliseconds;
use crate::types::entity_wrappers::SectorEntity;
use crate::types::module_counts::ModuleCounts;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, Res};
use economy::{BuyOrderData, BuyOrders, Inventory, PriceSetting, TradeOrder};
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID, GeneratorUpgradeManifest, ItemId, ItemManifest,
    UpgradeCostFactor, UpgradeEffect,
};
use std::collections::BTreeMap;
use std::iter::Sum;

/// Everything that's built inside a sector, in the way it matters to its generator.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectedModules {
    /// Everything that isn't mentioned below.
    pub normal: u32,
    /// Those only have turrets, so they need a lot less than all the others.
    pub defense: u32,
    /// Those on planets don't get any energy from the generator, but some of its upgrades care about them.
    pub buildings: u32,
}

impl ConnectedModules {
    /// How many energy cells they use up every minute.
    #[must_use]
    pub fn cells_per_minute(&self) -> u32 {
        let normal = self.normal * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
        let defense = self.defense * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
        normal + defense.div_ceil(DEFENSE_MODULES_PER_NORMAL_MODULE)
    }

    /// How many of them make an upgrade more expensive. It doesn't matter what kind of modules these are.
    #[must_use]
    pub fn count(&self, factor: UpgradeCostFactor) -> u32 {
        let modules = self.normal + self.defense;
        match factor {
            UpgradeCostFactor::StationModules => modules,
            UpgradeCostFactor::PlanetBuildings => self.buildings,
            UpgradeCostFactor::StationModulesAndPlanetBuildings => modules + self.buildings,
        }
    }
}

impl Sum for ConnectedModules {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            normal: a.normal + b.normal,
            defense: a.defense + b.defense,
            buildings: a.buildings + b.buildings,
        })
    }
}

impl FromIterator<(ConstructableModuleId, u32)> for ConnectedModules {
    fn from_iter<I: IntoIterator<Item = (ConstructableModuleId, u32)>>(iter: I) -> Self {
        let modules = iter.into_iter().map(|(module, amount)| match module {
            ConstructableModuleId::PlanetBuilding(_) => Self {
                buildings: amount,
                ..Self::default()
            },
            ConstructableModuleId::DefenseModule(_) => Self {
                defense: amount,
                ..Self::default()
            },
            _ => Self {
                normal: amount,
                ..Self::default()
            },
        });
        modules.sum()
    }
}

/// Figures out what the generator of a sector needs in order to keep on running.
#[derive(SystemParam)]
pub struct EnergyDemand<'w, 's> {
    items: Res<'w, ItemManifest>,
    upgrades: Res<'w, GeneratorUpgradeManifest>,
    sectors: Query<'w, 's, &'static SectorContents<Station>>,
    #[allow(clippy::type_complexity)]
    stations: Query<
        'w,
        's,
        (
            &'static StationExtensions,
            Option<&'static ProductionFacility>,
            Option<&'static Shipyard>,
        ),
    >,
}

impl EnergyDemand<'_, '_> {
    /// What has been built inside this sector, no matter who owns it and what it's doing.
    pub fn modules_in(&self, sector: SectorEntity) -> ConnectedModules {
        self.sectors
            .get(sector.into())
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| self.stations.get(x.into()).ok())
            .map(|(extensions, production, shipyard)| {
                let modules = ModuleCounts::new(extensions, production, shipyard);
                modules.iter().collect::<ConnectedModules>()
            })
            .sum()
    }

    /// How many energy cells the generator of this sector uses up every minute, or would use up if it wasn't dormant.
    pub fn cells_per_minute(&self, sector: SectorEntity) -> u32 {
        ENERGY_CELLS_PER_SECTOR_AND_MINUTE + self.modules_in(sector).cells_per_minute()
    }

    /// How long a single energy cell keeps the generator of this sector running.
    pub fn duration_per_cell(&self, sector: SectorEntity) -> Milliseconds {
        (MILLISECONDS_PER_MINUTE / Milliseconds::from(self.cells_per_minute(sector))).max(1)
    }

    /// How much all upgrades of the same kind need every minute, in the order in which players see them.
    pub fn goods_per_minute(
        &self,
        upgrade: &InstalledUpgrade,
        modules: ConnectedModules,
    ) -> Vec<(ItemId, u32)> {
        let Some(data) = self.upgrades.get(&upgrade.id) else {
            return Vec::new();
        };
        let modules = modules.count(data.costs_increase_with);
        let goods = data.goods.iter();
        goods
            .map(|x| (x.item_id, x.per_minute(upgrade.amount, modules)))
            .collect()
    }

    /// Everything that's needed every minute by all of these upgrades together.
    pub fn goods_of_all(
        &self,
        upgrades: &GeneratorUpgrades,
        modules: ConnectedModules,
    ) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::new();
        for upgrade in &upgrades.installed {
            for (item, amount) in self.goods_per_minute(upgrade, modules) {
                *result.entry(item).or_default() += amount;
            }
        }
        result
    }

    /// How long a full generator lasts.
    pub fn minutes_of_storage(&self, upgrades: &GeneratorUpgrades) -> u32 {
        let running = upgrades.installed.iter().filter(|x| x.is_running());
        let bonuses = running.filter_map(|x| {
            let data = self.upgrades.get(&x.id)?;
            (data.effect == UpgradeEffect::GeneratorStorage).then(|| data.bonus(x.amount))
        });
        GENERATOR_STORAGE_IN_MINUTES * (100 + bonuses.sum::<u32>()) / 100
    }

    /// The amount of energy cells inside a full generator.
    pub fn storage_for(&self, sector: SectorEntity, upgrades: &GeneratorUpgrades) -> u32 {
        self.cells_per_minute(sector) * self.minutes_of_storage(upgrades)
    }

    /// Needs to be called whenever something is built inside the sector or if anything about the upgrades changes, as the
    /// generator also needs to store something else then.
    ///
    /// Every item has its own limit, so they never take up the space of each other. Nobody delivers any goods for the
    /// upgrades of a dormant generator, because those wouldn't claim it.
    pub fn update_storage(
        &self,
        sector: SectorEntity,
        generator: &Generator,
        is_dormant: bool,
        inventory: &mut Inventory,
        buy_orders: &mut BuyOrders,
    ) {
        let mut per_minute = match is_dormant {
            true => BTreeMap::new(),
            false => self.goods_of_all(&generator.upgrades, self.modules_in(sector)),
        };
        *per_minute.entry(ENERGY_CELL_ITEM_ID).or_default() += self.cells_per_minute(sector);

        let minutes = self.minutes_of_storage(&generator.upgrades);
        let orders = per_minute.into_iter().filter_map(|(item, amount)| {
            let price = PriceSetting::Dynamic(self.items.get(&item)?.price);
            Some((item, BuyOrderData::new(amount * minutes, price)))
        });
        buy_orders.orders = orders.collect();
        buy_orders.update(inventory, &self.items);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{
        DOCKING_MODULE_T0_ID, DefenseModuleId, SPACEPORT_ID, STORAGE_MODULE_T0_ID, StorageModuleId,
    };
    use rstest::rstest;

    const STORAGE: ConstructableModuleId =
        ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
    const DOCKING: ConstructableModuleId =
        ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    const DEFENSE: ConstructableModuleId =
        ConstructableModuleId::DefenseModule(DefenseModuleId::from_name("beam_defense_module_t1"));
    const SPACEPORT: ConstructableModuleId = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);

    #[rstest]
    #[case::nothing(&[], 0)]
    #[case::normal(&[(STORAGE, 2), (DOCKING, 1)], 6)]
    #[case::better_ones_are_the_same(
        &[(ConstructableModuleId::StorageModule(StorageModuleId::from_name("storage_module_t2")), 1)],
        2
    )]
    #[case::five_defense_modules(&[(DEFENSE, 5)], 2)]
    #[case::defense_is_never_free(&[(DEFENSE, 1)], 1)]
    #[case::both(&[(STORAGE, 1), (DEFENSE, 10)], 6)]
    #[case::buildings_have_their_own_energy(&[(SPACEPORT, 3)], 0)]
    fn defense_modules_need_less_energy(
        #[case] modules: &[(ConstructableModuleId, u32)],
        #[case] expected: u32,
    ) {
        let modules: ConnectedModules = modules.iter().copied().collect();
        assert_eq!(expected, modules.cells_per_minute());
    }

    #[rstest]
    #[case::stations(UpgradeCostFactor::StationModules, 7)]
    #[case::planets(UpgradeCostFactor::PlanetBuildings, 3)]
    #[case::both(UpgradeCostFactor::StationModulesAndPlanetBuildings, 10)]
    fn all_modules_are_the_same_for_upgrades(
        #[case] factor: UpgradeCostFactor,
        #[case] expected: u32,
    ) {
        let modules = [(STORAGE, 2), (DEFENSE, 5), (SPACEPORT, 3)];
        let modules: ConnectedModules = modules.into_iter().collect();
        assert_eq!(expected, modules.count(factor));
    }
}
