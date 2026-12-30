use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::components::{SectorContents, Station, StationExtensions};
use crate::constants::{
    EMPTY_GENERATOR_PRICE_FACTOR, ENERGY_CELLS_PER_MODULE_AND_MINUTE,
    ENERGY_CELLS_PER_SECTOR_AND_MINUTE, GENERATOR_STORAGE_IN_MINUTES, MILLISECONDS_PER_MINUTE,
};
use crate::simulation_time::Milliseconds;
use crate::types::entity_wrappers::SectorEntity;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, Res};
use economy::{BuyOrderData, BuyOrders, Inventory, PriceSetting, TradeOrder};
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest, PriceRange, ProducerId};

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
    pub fn modules_in(&self, sector: SectorEntity) -> u32 {
        self.sectors
            .get(sector.into())
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| self.stations.get(x.into()).ok())
            .map(|(extensions, production, shipyard)| {
                let production = production.into_iter().flat_map(|x| &x.modules);
                let production = production.filter(|(id, _)| matches!(id, ProducerId::Module(_)));
                let production: u32 = production.map(|(_, x)| x.amount).sum();
                let shipyard = shipyard.map_or(0, |x| x.modules.values().map(|x| x.amount).sum());
                extensions.amount_of_modules() + production + shipyard
            })
            .sum()
    }

    /// How many energy cells the generator of this sector uses up every minute, or would use up if it wasn't dormant.
    pub fn cells_per_minute(&self, sector: SectorEntity) -> u32 {
        ENERGY_CELLS_PER_SECTOR_AND_MINUTE
            + self.modules_in(sector) * ENERGY_CELLS_PER_MODULE_AND_MINUTE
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
        // Even full generators pay as much as everybody else, otherwise traders would rather wait until they are almost empty.
        // Those that actually are need to be worth the longer way, as somebody might lose everything in there.
        let price = PriceRange::new(
            item.price.max,
            item.price.max * EMPTY_GENERATOR_PRICE_FACTOR,
        );
        buy_orders.orders = [(
            ENERGY_CELL_ITEM_ID,
            BuyOrderData::new(amount, PriceSetting::Dynamic(price)),
        )]
        .into_iter()
        .collect();
        buy_orders.update(inventory, &self.items);
    }
}
