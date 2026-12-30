use crate::PriceSetting;
use crate::{Inventory, InventoryElement};
use crate::{OrderData, TradeOrder};
use bevy::platform::collections::HashMap;
use bevy::prelude::Component;
use game_data::{ItemId, ItemManifest};

/// A component for any entity that actively tries to sell things.
#[derive(Component, Default)]
pub struct SellOrders {
    orders: HashMap<ItemId, SellOrderData>,
}

pub struct SellOrderData {
    pub amount: u32,
    pub price: u32,

    pub keep_at_least: u32,
    pub price_setting: PriceSetting,
}

impl SellOrderData {
    /// Amount and price depend on the inventory, so they'll need to be [updated](TradeOrder::update) before this can be used.
    pub fn new(keep_at_least: u32, price_setting: PriceSetting) -> Self {
        Self {
            amount: 0,
            price: 0,
            keep_at_least,
            price_setting,
        }
    }
}

impl SellOrders {
    /// Offers everything that's inside the inventory for free. Needs to be called again after every change.
    pub fn give_away(&mut self, inventory: &Inventory, item_manifest: &ItemManifest) {
        self.orders.retain(|item, _| inventory.get(item).is_some());
        for item in inventory.inventory().keys() {
            let order = SellOrderData::new(0, PriceSetting::Fixed(0));
            self.orders.entry(*item).or_insert(order);
        }
        self.update(inventory, item_manifest);
    }
}

impl TradeOrder<SellOrderData> for SellOrders {
    fn orders(&self) -> &HashMap<ItemId, SellOrderData> {
        &self.orders
    }

    fn orders_mut(&mut self) -> &mut HashMap<ItemId, SellOrderData> {
        &mut self.orders
    }
}

impl OrderData for SellOrderData {
    fn update_price(
        &mut self,
        remaining_capacity: u32,
        inventory_element: Option<&InventoryElement>,
    ) {
        // Prices depend on how much of the space that's available for this item is currently filled up.
        let item_capacity = inventory_element.map_or(remaining_capacity, |x| {
            x.storage_limit.unwrap_or(x.current + remaining_capacity)
        });

        let stored_amount = if let Some(inventory_element) = inventory_element {
            inventory_element.current - inventory_element.planned_selling
        } else {
            0
        };

        if stored_amount < self.keep_at_least {
            self.amount = 0;
            self.price = u32::MAX;
        } else {
            self.amount = stored_amount - self.keep_at_least;
            self.price = self
                .price_setting
                .calculate_price(stored_amount, item_capacity);
        }
    }
}
