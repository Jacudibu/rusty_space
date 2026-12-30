use bevy::prelude::{Deref, DerefMut};
use common::session_data::ShipTemplateId;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    PersistentCelestialId, PersistentConstructionSiteId, PersistentFactionId, PersistentStationId,
};
use common::types::queued_module::{QueuedModule, QueuedModuleId};
use common::types::ship_order::{ShipOrder, ShipOrderId};
use game_data::{
    ConstructableModuleId, DOCKING_MODULE_T0_ID, DockingModuleId, ENERGY_CELLS_RECIPE_SPACEPORT_ID,
    ItemId, ProducerId, RecipeId, SPACEPORT_ID, STORAGE_MODULE_T0_ID, ShipyardModuleId,
    StorageModuleId,
};
use persistence::data::{
    ColonySaveData, ConstructionSiteSaveData, FoundingSaveData, InventorySaveData,
    ProductionModuleQueueElementSaveData, ProductionModuleSaveData, ProductionSaveData,
    SaveDataCollection, SerializedBuyOrder, SerializedBuyOrderData, SerializedSellOrder,
    SerializedSellOrderData, ShipyardModuleSaveData, ShipyardSaveData, StationSaveData,
};
use std::num::NonZeroU32;

#[derive(Default)]
pub struct StationBuilder {
    data: Vec<IndividualStationBuilder>,
}

#[derive(Deref, DerefMut)]
pub struct IndividualStationBuilder {
    data: StationSaveData,
}

impl StationBuilder {
    pub fn add(
        &mut self,
        position: LocalHexPosition,
        name: impl Into<String>,
        owner: PersistentFactionId,
    ) -> &mut IndividualStationBuilder {
        self.data
            .push(IndividualStationBuilder::new(position, name, owner));
        self.data.last_mut().unwrap()
    }

    pub fn build(self) -> SaveDataCollection<StationSaveData> {
        SaveDataCollection {
            data: self.data.into_iter().map(|x| x.build()).collect(),
        }
    }
}

impl IndividualStationBuilder {
    pub fn new(
        position: LocalHexPosition,
        name: impl Into<String>,
        owner: PersistentFactionId,
    ) -> Self {
        Self {
            data: StationSaveData {
                id: PersistentStationId::next(),
                owner,
                position,
                orbit: None,
                name: name.into(),
                icon: Default::default(),
                buy_orders: None,
                sell_orders: None,
                production_modules: None,
                shipyard_modules: None,
                workforce: Default::default(),
                storage_modules: Vec::new(),
                docking_modules: Vec::new(),
                inventory: None,
                docking_bay: Default::default(),
                construction_site: None,
                colony: None,
            },
        }
    }

    /// Adds some storage and docking modules, as stations aren't able to do anything without those.
    pub fn with_basic_modules(&mut self) -> &mut Self {
        self.with_storage(2, STORAGE_MODULE_T0_ID)
            .with_docking(2, DOCKING_MODULE_T0_ID)
    }

    /// Disables automatic trade orders: This station will only trade the specified items, no matter which modules it has.
    pub fn with_buys(&mut self, buys: Vec<ItemId>) -> &mut Self {
        if self.buy_orders.is_none() {
            self.buy_orders = Some(SerializedBuyOrder { orders: Vec::new() })
        }

        if let Some(ref mut orders) = self.buy_orders {
            orders
                .orders
                .extend(buys.into_iter().map(|x| SerializedBuyOrderData {
                    item_id: x,
                    buy_up_to: None,
                    price_setting: None,
                }))
        }

        self
    }

    /// Disables automatic trade orders: This station will only trade the specified items, no matter which modules it has.
    pub fn with_sells(&mut self, buys: Vec<ItemId>) -> &mut Self {
        if self.sell_orders.is_none() {
            self.sell_orders = Some(SerializedSellOrder { orders: Vec::new() })
        }

        if let Some(ref mut orders) = self.sell_orders {
            orders
                .orders
                .extend(buys.into_iter().map(|x| SerializedSellOrderData {
                    item_id: x,
                    keep_at_least: None,
                    price_setting: None,
                }))
        }

        self
    }

    pub fn with_production(
        &mut self,
        amount: u32,
        producer: impl Into<ProducerId>,
        recipe: RecipeId,
    ) -> &mut Self {
        if self.production_modules.is_none() {
            self.production_modules = Some(ProductionSaveData {
                modules: Vec::new(),
            });
        }

        if let Some(ref mut production) = self.production_modules {
            production.modules.push(ProductionModuleSaveData {
                amount,
                module_id: producer.into(),
                queued_recipes: vec![ProductionModuleQueueElementSaveData {
                    recipe,
                    is_repeating: true,
                }],
                running_recipes: Vec::new(),
            });
        }

        self
    }

    pub fn with_shipyard(&mut self, amount: u32, module_id: ShipyardModuleId) -> &mut Self {
        self.shipyard().modules.push(ShipyardModuleSaveData {
            amount,
            module_id,
            active: Vec::new(),
        });
        self
    }

    /// Adds some ships to the queue of the shipyard, but only [Self::with_shipyard] makes it possible to build them.
    ///
    /// # Panics
    /// If the amount is 0.
    pub fn with_ship_order(&mut self, template: ShipTemplateId, amount: u32) -> &mut Self {
        self.shipyard().queue.push(ShipOrder {
            id: ShipOrderId::next(),
            template,
            amount: NonZeroU32::new(amount).expect("Nobody would order 0 ships"),
        });
        self
    }

    fn shipyard(&mut self) -> &mut ShipyardSaveData {
        self.shipyard_modules
            .get_or_insert_with(|| ShipyardSaveData {
                modules: Vec::new(),
                queue: Vec::new(),
            })
    }

    pub fn with_storage(&mut self, amount: u32, module_id: StorageModuleId) -> &mut Self {
        self.storage_modules.push((module_id, amount));
        self
    }

    pub fn with_docking(&mut self, amount: u32, module_id: DockingModuleId) -> &mut Self {
        self.docking_modules.push((module_id, amount));
        self
    }

    pub fn with_construction_site(
        &mut self,
        queue: Vec<ConstructableModuleId>,
        current_progress: f32,
    ) -> &mut Self {
        // There's no need to persist any buy orders, they are derived from whatever still needs to be built.
        self.construction_site = Some(ConstructionSiteSaveData {
            id: PersistentConstructionSiteId::next(),
            queue: queue
                .into_iter()
                .map(|module| QueuedModule {
                    id: QueuedModuleId::next(),
                    module,
                })
                .collect(),
            replaced_modules: Vec::new(),
            current_progress,
            next_construction_step: None,
            inventory: InventorySaveData::default(),
            docking_bay: Default::default(),
            founding: None,
        });
        self
    }

    /// Settles on a planet and builds a spaceport there. The station needs to be at the same position as the planet.
    pub fn with_colony(&mut self, planet: PersistentCelestialId) -> &mut Self {
        self.colony = Some(ColonySaveData {
            planet,
            buildings: vec![(SPACEPORT_ID, 1)],
        });
        self.with_production(1, SPACEPORT_ID, ENERGY_CELLS_RECIPE_SPACEPORT_ID)
    }

    /// Same as [Self::with_colony], but nobody has built the spaceport yet.
    pub fn with_new_colony(&mut self, planet: PersistentCelestialId) -> &mut Self {
        let spaceport = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
        self.with_construction_site(vec![spaceport], 0.0);
        if let Some(site) = &mut self.construction_site {
            site.founding = Some(FoundingSaveData {
                delivery: None,
                construction: None,
                missing_items: 0,
            });
        }
        self.colony = Some(ColonySaveData {
            planet,
            buildings: Vec::new(),
        });
        self
    }

    pub fn build(self) -> StationSaveData {
        self.data
    }
}
