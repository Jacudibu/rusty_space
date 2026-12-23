use crate::utility::trade_plan::{SalePlan, TradePlan};
use bevy::platform::collections::HashMap;
use bevy::prelude::Entity;
use common::types::entity_wrappers::TypedEntity;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{ItemId, ItemManifest};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Everything that can be bought or sold right now, sorted in a way that makes it easy to find the best deals.
///
/// Prices and amounts change with every trade, so everyone involved in one needs to be [updated](Self::update) afterwards.
#[derive(Default)]
pub struct Market {
    /// Sorted, so there's a deterministic result if there are multiple deals with the same profit.
    items: BTreeMap<ItemId, ItemOffers>,
    /// The items which are currently listed for each entity.
    listed_items: HashMap<Entity, Vec<ItemId>>,
}

#[derive(Default)]
struct ItemOffers {
    /// Highest price first.
    buyers: Vec<Offer>,
    /// Lowest price first.
    sellers: Vec<Offer>,
}

#[derive(Copy, Clone)]
struct Offer {
    entity: Entity,
    price: u32,
    /// Always greater than 0.
    amount: u32,
}

impl Market {
    /// Replaces all offers of the given entity.
    pub fn update(
        &mut self,
        entity: Entity,
        inventory: &Inventory,
        buy_orders: Option<&BuyOrders>,
        sell_orders: Option<&SellOrders>,
        item_manifest: &ItemManifest,
    ) {
        let listed_items = self.listed_items.entry(entity).or_default();
        for item_id in listed_items.drain(..) {
            if let Some(offers) = self.items.get_mut(&item_id) {
                offers.buyers.retain(|x| x.entity != entity);
                offers.sellers.retain(|x| x.entity != entity);
            }
        }

        for (item_id, order) in buy_orders.iter().flat_map(|x| x.orders()) {
            // Other items might already take up all the space
            let amount = order
                .amount
                .min(inventory.remaining_space_for(item_id, item_manifest));
            if amount == 0 {
                continue;
            }

            let offers = self.items.entry(*item_id).or_default();
            insert_sorted(
                &mut offers.buyers,
                Offer {
                    entity,
                    price: order.price,
                    amount,
                },
                |x| Reverse(x.price),
            );
            listed_items.push(*item_id);
        }

        for (item_id, order) in sell_orders.iter().flat_map(|x| x.orders()) {
            if order.amount == 0 {
                continue;
            }

            let offers = self.items.entry(*item_id).or_default();
            insert_sorted(
                &mut offers.sellers,
                Offer {
                    entity,
                    price: order.price,
                    amount: order.amount,
                },
                |x| x.price,
            );
            listed_items.push(*item_id);
        }
    }

    /// Finds the trade run with the highest profit for a ship with the provided inventory.
    #[must_use]
    pub fn find_best_trade_run(
        &self,
        inventory: &Inventory,
        item_manifest: &ItemManifest,
    ) -> Option<TradePlan> {
        let mut best_plan: Option<TradePlan> = None;

        for (item_id, offers) in &self.items {
            let space = inventory.remaining_space_for(item_id, item_manifest);
            let min_profit = best_plan.as_ref().map_or(0, |x| x.profit);
            if let Some(plan) = offers.find_best_trade_run(*item_id, space, min_profit) {
                best_plan = Some(plan);
            }
        }

        best_plan
    }

    /// Finds out where the ship is able to earn the most by selling a single item from the provided inventory.
    #[must_use]
    pub fn find_best_sale(&self, ship: Entity, inventory: &Inventory) -> Option<SalePlan> {
        let mut best_plan: Option<SalePlan> = None;

        for (item_id, offers) in &self.items {
            let available = inventory.amount_available_for_sale(item_id);
            let min_revenue = best_plan.as_ref().map_or(0, |x| x.revenue);
            if let Some(plan) = offers.find_best_sale(*item_id, ship, available, min_revenue) {
                best_plan = Some(plan);
            }
        }

        best_plan
    }
}

/// Entities with the same priority remain in the order in which they've been inserted.
fn insert_sorted<K: Ord>(offers: &mut Vec<Offer>, offer: Offer, key: impl Fn(&Offer) -> K) {
    let position = offers.partition_point(|x| key(x) <= key(&offer));
    offers.insert(position, offer);
}

impl ItemOffers {
    /// Returns None if there's nothing that exceeds the `min_profit`.
    ///
    /// The offers with the best prices come first, so we are able to stop as soon as the remaining ones wouldn't be
    /// good enough even if they'd fill up the entire ship. Usually, that's the case right after the very first pair.
    fn find_best_trade_run(
        &self,
        item_id: ItemId,
        space: u32,
        min_profit: u64,
    ) -> Option<TradePlan> {
        let calculate_profit = |buyer: &Offer, seller: &Offer, amount: u32| {
            buyer.price.saturating_sub(seller.price) as u64 * amount as u64
        };

        let cheapest_seller = self.sellers.first()?;
        let mut best_profit = min_profit;
        let mut best_plan = None;

        for buyer in &self.buyers {
            if calculate_profit(buyer, cheapest_seller, space) <= best_profit {
                break;
            }

            let max_amount = space.min(buyer.amount);
            for seller in &self.sellers {
                if calculate_profit(buyer, seller, max_amount) <= best_profit {
                    break;
                }
                if buyer.entity == seller.entity {
                    continue;
                }

                // TODO: Add custom defined minimum amount so the player has an option to tell ships to not ferry around 1 item
                let amount = max_amount.min(seller.amount);
                let profit = calculate_profit(buyer, seller, amount);
                if profit > best_profit {
                    best_profit = profit;
                    best_plan = Some(TradePlan {
                        item_id,
                        amount,
                        profit,
                        seller: TypedEntity::AnyWithInventory(seller.entity),
                        buyer: TypedEntity::AnyWithInventory(buyer.entity),
                    });
                }
            }
        }

        best_plan
    }

    /// Returns None if there's nothing that exceeds the `min_revenue`.
    ///
    /// Just like above, there's no need to look at the remaining buyers once their price is too low.
    fn find_best_sale(
        &self,
        item_id: ItemId,
        ship: Entity,
        available: u32,
        min_revenue: u64,
    ) -> Option<SalePlan> {
        let mut best_revenue = min_revenue;
        let mut best_plan = None;

        for buyer in &self.buyers {
            if buyer.price as u64 * available as u64 <= best_revenue {
                break;
            }
            if buyer.entity == ship {
                continue;
            }

            let amount = available.min(buyer.amount);
            let revenue = buyer.price as u64 * amount as u64;
            if revenue > best_revenue {
                best_revenue = revenue;
                best_plan = Some(SalePlan {
                    item_id,
                    amount,
                    revenue,
                    buyer: TypedEntity::AnyWithInventory(buyer.entity),
                });
            }
        }

        best_plan
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::IRON_ORE_ITEM_ID;
    use rand::rngs::StdRng;
    use rand::{RngExt, SeedableRng};

    /// Every trader consists of a price and an amount.
    fn create_offers(buyers: &[(u32, u32)], sellers: &[(u32, u32)]) -> ItemOffers {
        let mut entity = 0;
        let mut create_offer = |(price, amount): &(u32, u32)| {
            entity += 1;
            Offer {
                entity: Entity::from_raw_u32(entity).unwrap(),
                price: *price,
                amount: *amount,
            }
        };

        let mut offers = ItemOffers::default();
        for buyer in buyers {
            insert_sorted(&mut offers.buyers, create_offer(buyer), |x| {
                Reverse(x.price)
            });
        }
        for seller in sellers {
            insert_sorted(&mut offers.sellers, create_offer(seller), |x| x.price);
        }
        offers
    }

    fn find_best_profit(offers: &ItemOffers, space: u32) -> Option<u64> {
        offers
            .find_best_trade_run(IRON_ORE_ITEM_ID, space, 0)
            .map(|x| x.profit)
    }

    #[test]
    fn better_prices_are_preferred() {
        let offers = create_offers(&[(80, 10), (100, 10)], &[(50, 10), (20, 10)]);
        assert_eq!(Some((100 - 20) * 5), find_best_profit(&offers, 5));
    }

    #[test]
    fn higher_amounts_might_be_worth_more_than_better_prices() {
        let offers = create_offers(&[(100, 1), (90, 10)], &[(10, 2), (20, 10)]);
        assert_eq!(Some((90 - 20) * 10), find_best_profit(&offers, 10));
        assert_eq!(Some(100 - 10), find_best_profit(&offers, 1));
    }

    #[test]
    fn trades_without_profit_are_ignored() {
        assert_eq!(None, find_best_profit(&create_offers(&[], &[]), 10));
        assert_eq!(
            None,
            find_best_profit(&create_offers(&[(50, 10)], &[(50, 10), (60, 10)]), 10)
        );
        assert_eq!(
            None,
            find_best_profit(&create_offers(&[(60, 10)], &[(50, 10)]), 0)
        );
    }

    #[test]
    fn nobody_trades_with_themselves() {
        let mut offers = create_offers(&[(100, 10), (60, 10)], &[(50, 10)]);
        offers.sellers.insert(
            0,
            Offer {
                price: 10,
                ..offers.buyers[0]
            },
        );
        assert_eq!(Some((60 - 10) * 10), find_best_profit(&offers, 10));
    }

    #[test]
    fn traders_with_equal_prices_take_turns() {
        let mut offers = create_offers(&[(100, 10)], &[(50, 10), (50, 10)]);
        let first = offers.sellers.remove(0);
        insert_sorted(&mut offers.sellers, first, |x| x.price);
        assert_eq!(first.entity, offers.sellers[1].entity);
    }

    /// We don't look at every combination, but that shouldn't change the outcome.
    #[test]
    fn nothing_is_better_than_the_best_trade_run() {
        let mut rng = StdRng::seed_from_u64(42);
        let mut profitable = 0;

        for _ in 0..5000 {
            let mut create_traders = || -> Vec<(u32, u32)> {
                (0..rng.random_range(0..8))
                    .map(|_| (rng.random_range(1..20), rng.random_range(1..20)))
                    .collect()
            };
            let (buyers, sellers) = (create_traders(), create_traders());
            let space = rng.random_range(0..20);

            let expected = buyers
                .iter()
                .flat_map(|buyer| sellers.iter().map(move |seller| (buyer, seller)))
                .map(|(buyer, seller)| {
                    buyer.0.saturating_sub(seller.0) as u64
                        * space.min(buyer.1).min(seller.1) as u64
                })
                .max()
                .filter(|x| *x > 0);
            let actual = find_best_profit(&create_offers(&buyers, &sellers), space);

            assert_eq!(expected, actual, "{space}: {buyers:?} {sellers:?}");
            profitable += expected.is_some() as u32;

            let expected = buyers
                .iter()
                .map(|buyer| buyer.0 as u64 * space.min(buyer.1) as u64)
                .max()
                .filter(|x| *x > 0);
            let actual = create_offers(&buyers, &[])
                .find_best_sale(IRON_ORE_ITEM_ID, Entity::PLACEHOLDER, space, 0)
                .map(|x| x.revenue);
            assert_eq!(expected, actual, "{space}: {buyers:?}");
        }
        assert!(profitable > 1000);
    }

    #[test]
    fn nobody_sells_to_themselves() {
        let offers = create_offers(&[(100, 10), (60, 10)], &[]);
        let sale = offers
            .find_best_sale(IRON_ORE_ITEM_ID, offers.buyers[0].entity, 5, 0)
            .unwrap();
        assert_eq!(60 * 5, sale.revenue);
        assert_eq!(offers.buyers[1].entity, Entity::from(sale.buyer));
    }
}
