use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::components::{SectorContents, Station, StationExtensions};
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
use game_data::{ConstructableModuleId, ENERGY_CELL_ITEM_ID, ItemManifest};
use std::iter::Sum;

/// How many modules get their energy from the generator of the sector.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectedModules {
    /// Everything that isn't mentioned below.
    pub normal: u32,
    /// Those only have turrets, so they need a lot less than all the others.
    pub defense: u32,
}

impl ConnectedModules {
    /// How many energy cells they use up every minute.
    #[must_use]
    pub fn cells_per_minute(&self) -> u32 {
        let normal = self.normal * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
        let defense = self.defense * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
        normal + defense.div_ceil(DEFENSE_MODULES_PER_NORMAL_MODULE)
    }
}

impl Sum for ConnectedModules {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            normal: a.normal + b.normal,
            defense: a.defense + b.defense,
        })
    }
}

impl FromIterator<(ConstructableModuleId, u32)> for ConnectedModules {
    /// Skips buildings on planets, because those aren't connected to the generator.
    fn from_iter<I: IntoIterator<Item = (ConstructableModuleId, u32)>>(iter: I) -> Self {
        let modules = iter.into_iter().map(|(module, amount)| match module {
            ConstructableModuleId::PlanetBuilding(_) => Self::default(),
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
    /// How many modules have been built inside this sector, no matter who owns them and what they are doing.
    /// Buildings on planets aren't connected to the generator.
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

    /// The amount of energy cells inside a full generator.
    pub fn storage_for(&self, sector: SectorEntity) -> u32 {
        self.cells_per_minute(sector) * GENERATOR_STORAGE_IN_MINUTES
    }

    /// Needs to be called whenever something is built inside the sector, as the generator also needs more storage then.
    pub fn update_storage(
        &self,
        sector: SectorEntity,
        inventory: &mut Inventory,
        buy_orders: &mut BuyOrders,
    ) {
        let amount = self.storage_for(sector);
        let item = &self.items[ENERGY_CELL_ITEM_ID];

        inventory.set_capacity(amount * item.size);
        buy_orders.orders = [(
            ENERGY_CELL_ITEM_ID,
            BuyOrderData::new(amount, PriceSetting::Dynamic(item.price)),
        )]
        .into_iter()
        .collect();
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
    #[case::buildings(&[(SPACEPORT, 3)], 0)]
    fn defense_modules_need_less_energy(
        #[case] modules: &[(ConstructableModuleId, u32)],
        #[case] expected: u32,
    ) {
        let modules: ConnectedModules = modules.iter().copied().collect();
        assert_eq!(expected, modules.cells_per_minute());
    }
}
