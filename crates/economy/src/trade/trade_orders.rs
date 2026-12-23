use crate::Inventory;
use crate::InventoryElement;
use bevy::platform::collections::HashMap;
use bevy::prelude::Component;
use game_data::{ItemId, ItemManifest};

pub trait TradeOrder<TOrderData: OrderData>: Default + Component {
    fn orders(&self) -> &HashMap<ItemId, TOrderData>;
    fn orders_mut(&mut self) -> &mut HashMap<ItemId, TOrderData>;

    /// Updates the prices for all orders given the current inventory situation.
    fn update(&mut self, inventory: &Inventory, item_manifest: &ItemManifest) {
        for (item_id, order) in self.orders_mut() {
            order.update_price(
                inventory.remaining_space_for(item_id, item_manifest),
                inventory.get(item_id),
            );
        }
    }

    fn is_empty(&self) -> bool {
        self.orders().is_empty()
    }

    fn from_vec(vec: Vec<(ItemId, TOrderData)>) -> Self {
        let mut result = Self::default();
        let orders = result.orders_mut();

        for (item_id, order) in vec {
            orders.insert(item_id, order);
        }

        result
    }
}

pub trait OrderData {
    /// Updates the order amount and cached price
    fn update_price(&mut self, capacity: u32, inventory_element: Option<&InventoryElement>);
}
