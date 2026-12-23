use bevy::prelude::{Entity, Query, With};
use common::components::InSector;
use common::types::entity_wrappers::TypedEntity;
use economy::{BuyOrders, Inventory, TradeOrder};
use game_data::ItemId;

/// Describes a complete trade run - first we buy cheap, then we sell high!
pub struct TradePlan {
    /// The [ItemId] of the item that's being traded.
    pub item_id: ItemId,
    /// The amount we are trading.
    pub amount: u32,
    /// The expected profit from this trade plan.
    pub profit: u64,
    /// The entity that's going to sell us their good.
    pub seller: TypedEntity,
    /// The entity that's going to buy our goods.
    pub buyer: TypedEntity,
}

impl TradePlan {
    pub fn sell_anything_from_inventory(
        seller: Entity,
        inventory: &Inventory,
        buy_orders: &Query<(Entity, &BuyOrders), With<InSector>>,
    ) -> Option<Self> {
        let mut best_offer: Option<TradePlan> = None;

        for (buyer, buy_orders) in buy_orders.iter() {
            if seller == buyer {
                continue;
            }

            for (item_id, inventory_entry) in inventory.inventory() {
                if let Some(buy_order) = buy_orders.orders().get(item_id) {
                    let amount = inventory_entry.total.min(buy_order.amount);
                    if amount == 0 {
                        continue;
                    }

                    let profit = buy_order.price as u64 * amount as u64;

                    let is_this_a_better_offer = if let Some(existing_offer) = &best_offer {
                        profit > existing_offer.profit
                    } else {
                        true
                    };

                    if is_this_a_better_offer {
                        best_offer = Some(TradePlan {
                            item_id: *item_id,
                            amount,
                            profit,
                            seller: TypedEntity::AnyWithInventory(seller),
                            buyer: TypedEntity::AnyWithInventory(buyer),
                        });
                    }
                }
            }
        }

        best_offer
    }
}
