use crate::utility::danger::Danger;
use crate::utility::trade_plan::{Income, SalePlan, TradePlan};
use bevy::platform::collections::HashMap;
use bevy::prelude::Entity;
use common::types::entity_wrappers::TypedEntity;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{ItemId, ItemManifest};
use std::borrow::Cow;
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
    /// Nobody trades with somebody who is in a sector full of enemies.
    danger: Danger,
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
    position: SectorPosition,
    price: u32,
    /// Always greater than 0.
    amount: u32,
}

/// What a ship is looking for.
#[derive(Copy, Clone, Default)]
pub struct TradeFilter<'a> {
    /// Nobody else gets anything. None if there's no limit.
    pub buyers: Option<&'a [Entity]>,
    /// Nothing is bought anywhere else. None if there's no limit.
    pub sellers: Option<&'a [Entity]>,
    /// Compares trade runs by what's delivered, no matter how much that costs.
    pub ignore_costs: bool,
}

/// They are still sorted afterwards.
fn only<'a>(offers: &'a [Offer], entities: Option<&[Entity]>) -> Cow<'a, [Offer]> {
    match entities {
        None => Cow::Borrowed(offers),
        Some(entities) => {
            let offers = offers.iter().filter(|x| entities.contains(&x.entity));
            Cow::Owned(offers.copied().collect())
        }
    }
}

impl Market {
    /// Still empty.
    pub fn new(danger: Danger) -> Self {
        Self {
            danger,
            ..Default::default()
        }
    }

    /// Everyone who's in one of these sectors has to wait until our ships don't have to fear anything in there.
    pub fn danger(&self) -> &Danger {
        &self.danger
    }

    /// Replaces all offers of the given entity.
    pub fn update(
        &mut self,
        entity: Entity,
        position: SectorPosition,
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
                    position,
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
                    position,
                    price: order.price,
                    amount: order.amount,
                },
                |x| x.price,
            );
            listed_items.push(*item_id);
        }
    }

    /// Finds the trade run with the highest income for a ship with the provided inventory.
    /// Not every buyer accepts goods from everybody, so `may_sell_to` tells which ones are fine with this ship.
    #[must_use]
    pub fn find_best_trade_run(
        &self,
        position: SectorPosition,
        inventory: &Inventory,
        item_manifest: &ItemManifest,
        filter: TradeFilter,
        may_sell_to: impl Fn(Entity) -> bool,
        mut distance: impl FnMut(SectorPosition, SectorPosition) -> Option<u32>,
    ) -> Option<TradePlan> {
        let mut best_plan: Option<TradePlan> = None;

        for (item_id, offers) in &self.items {
            let space = inventory.remaining_space_for(item_id, item_manifest);
            let min_income = best_plan.as_ref().map_or(Income::NONE, |x| x.income);
            let plan = offers.find_best_trade_run(
                *item_id,
                position,
                space,
                min_income,
                filter,
                &may_sell_to,
                &mut distance,
            );
            if plan.is_some() {
                best_plan = plan;
            }
        }

        best_plan
    }

    /// Finds out where the ship is able to earn the most by selling a single item from the provided inventory.
    /// See [Self::find_best_trade_run] for `may_sell_to`.
    #[must_use]
    pub fn find_best_sale(
        &self,
        ship: Entity,
        position: SectorPosition,
        inventory: &Inventory,
        may_sell_to: impl Fn(Entity) -> bool,
        mut distance: impl FnMut(SectorPosition, SectorPosition) -> Option<u32>,
    ) -> Option<SalePlan> {
        let mut best_plan: Option<SalePlan> = None;

        for (item_id, offers) in &self.items {
            let available = inventory.surplus(item_id);
            let min_income = best_plan.as_ref().map_or(Income::NONE, |x| x.income);
            let plan = offers.find_best_sale(
                *item_id,
                ship,
                position,
                available,
                min_income,
                &may_sell_to,
                &mut distance,
            );
            if plan.is_some() {
                best_plan = plan;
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
    /// Returns None if there's nothing that's better than the `min_income`.
    ///
    /// The offers with the best prices come first, so we are able to stop as soon as the remaining ones wouldn't be
    /// good enough even if they'd fill up the entire ship and there was no distance to travel.
    #[allow(clippy::too_many_arguments)]
    fn find_best_trade_run(
        &self,
        item_id: ItemId,
        position: SectorPosition,
        space: u32,
        min_income: Income,
        filter: TradeFilter,
        may_sell_to: &impl Fn(Entity) -> bool,
        distance: &mut impl FnMut(SectorPosition, SectorPosition) -> Option<u32>,
    ) -> Option<TradePlan> {
        const STOPS: u32 = 2;
        let calculate_income = |buyer: &Offer, seller: &Offer, amount: u32, distance: u32| {
            let costs = if filter.ignore_costs { 0 } else { seller.price };
            let profit = buyer.price.saturating_sub(costs) as u64 * amount as u64;
            Income::new(profit, distance, STOPS)
        };

        let buyers = only(&self.buyers, filter.buyers);
        let sellers = only(&self.sellers, filter.sellers);
        let highest_bidder = buyers.first()?;
        let mut best_income = min_income;
        let mut best_plan = None;

        for seller in sellers.iter() {
            if !calculate_income(highest_bidder, seller, space, 0).is_better_than(&best_income) {
                break;
            }
            let Some(distance_to_seller) = distance(position, seller.position) else {
                continue;
            };

            let max_amount = space.min(seller.amount);
            for buyer in buyers.iter() {
                if !calculate_income(buyer, seller, max_amount, distance_to_seller)
                    .is_better_than(&best_income)
                {
                    break;
                }
                if buyer.entity == seller.entity || !may_sell_to(buyer.entity) {
                    continue;
                }
                let Some(distance_to_buyer) = distance(seller.position, buyer.position) else {
                    continue;
                };

                // TODO: Add custom defined minimum amount so the player has an option to tell ships to not ferry around 1 item
                let amount = max_amount.min(buyer.amount);
                let total_distance = distance_to_seller + distance_to_buyer;
                let income = calculate_income(buyer, seller, amount, total_distance);
                if income.is_better_than(&best_income) {
                    best_income = income;
                    best_plan = Some(TradePlan {
                        item_id,
                        amount,
                        income,
                        seller: TypedEntity::AnyWithInventory(seller.entity),
                        buyer: TypedEntity::AnyWithInventory(buyer.entity),
                    });
                }
            }
        }

        best_plan
    }

    /// Returns None if there's nothing that's better than the `min_income`.
    ///
    /// Just like above, there's no need to look at the remaining buyers once their price is too low.
    #[allow(clippy::too_many_arguments)]
    fn find_best_sale(
        &self,
        item_id: ItemId,
        ship: Entity,
        position: SectorPosition,
        available: u32,
        min_income: Income,
        may_sell_to: &impl Fn(Entity) -> bool,
        distance: &mut impl FnMut(SectorPosition, SectorPosition) -> Option<u32>,
    ) -> Option<SalePlan> {
        const STOPS: u32 = 1;
        let calculate_income = |buyer: &Offer, amount: u32, distance: u32| {
            Income::new(buyer.price as u64 * amount as u64, distance, STOPS)
        };

        let mut best_income = min_income;
        let mut best_plan = None;

        for buyer in &self.buyers {
            if !calculate_income(buyer, available, 0).is_better_than(&best_income) {
                break;
            }
            if buyer.entity == ship || !may_sell_to(buyer.entity) {
                continue;
            }
            let Some(distance) = distance(position, buyer.position) else {
                continue;
            };

            let amount = available.min(buyer.amount);
            let income = calculate_income(buyer, amount, distance);
            if income.is_better_than(&best_income) {
                best_income = income;
                best_plan = Some(SalePlan {
                    item_id,
                    amount,
                    income,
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
    use bevy::prelude::Vec2;
    use game_data::IRON_ORE_ITEM_ID;
    use rand::rngs::ChaCha8Rng;
    use rand::{RngExt, SeedableRng};

    /// The price, the amount, and where they are.
    type Trader = (u32, u32, f32);

    fn position_at(x: f32) -> SectorPosition {
        SectorPosition::new(Entity::PLACEHOLDER.into(), Vec2::new(x, 0.0))
    }

    fn distance(from: SectorPosition, to: SectorPosition) -> Option<u32> {
        Some(from.local_position.distance(to.local_position) as u32)
    }

    fn create_offers(buyers: &[Trader], sellers: &[Trader]) -> ItemOffers {
        let mut entity = 0;
        let mut create_offer = |(price, amount, position): &Trader| {
            entity += 1;
            Offer {
                entity: Entity::from_raw_u32(entity).unwrap(),
                position: position_at(*position),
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

    /// The ship is always at position 0.
    fn find_best_trade_run(offers: &ItemOffers, space: u32) -> Option<TradePlan> {
        offers.find_best_trade_run(
            IRON_ORE_ITEM_ID,
            position_at(0.0),
            space,
            Income::NONE,
            TradeFilter::default(),
            &|_| true,
            &mut distance,
        )
    }

    fn find_best_sale(offers: &ItemOffers, ship: Entity, available: u32) -> Option<SalePlan> {
        offers.find_best_sale(
            IRON_ORE_ITEM_ID,
            ship,
            position_at(0.0),
            available,
            Income::NONE,
            &|_| true,
            &mut distance,
        )
    }

    fn find_best_profit(offers: &ItemOffers, space: u32) -> Option<u64> {
        find_best_trade_run(offers, space).map(|x| x.income.profit)
    }

    #[test]
    fn better_prices_are_preferred() {
        let offers = create_offers(
            &[(80, 10, 0.0), (100, 10, 0.0)],
            &[(50, 10, 0.0), (20, 10, 0.0)],
        );
        assert_eq!(Some((100 - 20) * 5), find_best_profit(&offers, 5));
    }

    #[test]
    fn higher_amounts_might_be_worth_more_than_better_prices() {
        let offers = create_offers(
            &[(100, 1, 0.0), (90, 10, 0.0)],
            &[(10, 2, 0.0), (20, 10, 0.0)],
        );
        assert_eq!(Some((90 - 20) * 10), find_best_profit(&offers, 10));
        assert_eq!(Some(100 - 10), find_best_profit(&offers, 1));
    }

    #[test]
    fn slightly_better_prices_are_not_worth_a_detour() {
        let far_away = 5000.0;

        let offers = create_offers(&[(150, 10, 0.0), (151, 10, far_away)], &[(50, 10, 0.0)]);
        assert_eq!(Some((150 - 50) * 10), find_best_profit(&offers, 10));

        let offers = create_offers(&[(150, 10, 0.0)], &[(50, 10, 0.0), (49, 10, far_away)]);
        assert_eq!(Some((150 - 50) * 10), find_best_profit(&offers, 10));

        let offers = create_offers(&[(150, 10, 0.0), (151, 10, far_away)], &[]);
        let sale = find_best_sale(&offers, Entity::PLACEHOLDER, 10).unwrap();
        assert_eq!(150 * 10, sale.income.profit);
    }

    #[test]
    fn a_lot_more_money_is_worth_a_detour() {
        let far_away = 5000.0;

        let offers = create_offers(&[(150, 10, 0.0), (500, 10, far_away)], &[(50, 10, 0.0)]);
        assert_eq!(Some((500 - 50) * 10), find_best_profit(&offers, 10));

        let offers = create_offers(&[(150, 10, 0.0), (1000, 10, far_away)], &[]);
        let sale = find_best_sale(&offers, Entity::PLACEHOLDER, 10).unwrap();
        assert_eq!(1000 * 10, sale.income.profit);
    }

    #[test]
    fn traders_which_can_not_be_reached_are_ignored() {
        let offers = create_offers(
            &[(100, 10, 0.0), (900, 10, 1.0)],
            &[(50, 10, 0.0), (10, 10, 1.0)],
        );
        let mut distance = |from: SectorPosition, to: SectorPosition| {
            let is_reachable = |x: SectorPosition| x.local_position.x == 0.0;
            (is_reachable(from) && is_reachable(to)).then_some(0)
        };

        let ship = position_at(0.0);
        let run = offers.find_best_trade_run(
            IRON_ORE_ITEM_ID,
            ship,
            10,
            Income::NONE,
            TradeFilter::default(),
            &|_| true,
            &mut distance,
        );
        assert_eq!((100 - 50) * 10, run.unwrap().income.profit);

        let sale = offers.find_best_sale(
            IRON_ORE_ITEM_ID,
            Entity::PLACEHOLDER,
            ship,
            10,
            Income::NONE,
            &|_| true,
            &mut distance,
        );
        assert_eq!(100 * 10, sale.unwrap().income.profit);
    }

    #[test]
    fn nobody_sells_to_buyers_which_are_not_interested_in_their_goods() {
        let offers = create_offers(&[(100, 10, 0.0), (90, 10, 0.0)], &[(50, 10, 0.0)]);
        let picky = offers.buyers[0].entity;
        let may_sell_to = |x| x != picky;
        let ship = position_at(0.0);

        let run = offers.find_best_trade_run(
            IRON_ORE_ITEM_ID,
            ship,
            10,
            Income::NONE,
            TradeFilter::default(),
            &may_sell_to,
            &mut distance,
        );
        assert_eq!((90 - 50) * 10, run.unwrap().income.profit);

        let sale = offers.find_best_sale(
            IRON_ORE_ITEM_ID,
            Entity::PLACEHOLDER,
            ship,
            10,
            Income::NONE,
            &may_sell_to,
            &mut distance,
        );
        assert_eq!(90 * 10, sale.unwrap().income.profit);
    }

    #[test]
    fn trades_without_profit_are_ignored() {
        let buyer = (50, 10, 0.0);
        let offers = create_offers(&[], &[]);
        assert_eq!(None, find_best_profit(&offers, 10));
        let offers = create_offers(&[buyer], &[(50, 10, 0.0), (60, 10, 0.0)]);
        assert_eq!(None, find_best_profit(&offers, 10));
        let offers = create_offers(&[buyer], &[(40, 10, 0.0)]);
        assert_eq!(None, find_best_profit(&offers, 0));
    }

    #[test]
    fn nobody_trades_with_themselves() {
        let mut offers = create_offers(&[(100, 10, 0.0), (60, 10, 0.0)], &[(50, 10, 0.0)]);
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
        let mut offers = create_offers(&[(100, 10, 0.0)], &[(50, 10, 0.0), (50, 10, 0.0)]);
        let first = offers.sellers.remove(0);
        insert_sorted(&mut offers.sellers, first, |x| x.price);
        assert_eq!(first.entity, offers.sellers[1].entity);
    }

    /// We don't look at every combination, but that shouldn't change the outcome.
    #[test]
    fn nothing_is_better_than_the_best_trade_run() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut profitable = 0;
        let mut less_than_maximum_profit = 0;

        let best_income = |incomes: &mut dyn Iterator<Item = Income>| {
            incomes.fold(
                Income::NONE,
                |best, x| {
                    if x.is_better_than(&best) { x } else { best }
                },
            )
        };
        // There might be multiple ones which are equally good
        let assert_equally_good = |expected: Income, actual: Option<Income>, context: &str| {
            let actual = actual.unwrap_or(Income::NONE);
            assert!(
                !expected.is_better_than(&actual) && !actual.is_better_than(&expected),
                "{expected:?} != {actual:?}, {context}"
            );
        };

        for _ in 0..5000 {
            let mut create_traders = || -> Vec<Trader> {
                (0..rng.random_range(0..8))
                    .map(|_| {
                        (
                            rng.random_range(1..20),
                            rng.random_range(1..20),
                            rng.random_range(-5000.0..5000.0),
                        )
                    })
                    .collect()
            };
            let (buyers, sellers) = (create_traders(), create_traders());
            let space = rng.random_range(0..20);
            let context = format!("{space}: {buyers:?} {sellers:?}");
            let offers = create_offers(&buyers, &sellers);

            let distance = |a: f32, b: f32| distance(position_at(a), position_at(b)).unwrap();
            let expected = best_income(&mut buyers.iter().flat_map(|buyer| {
                sellers.iter().map(move |seller| {
                    let amount = space.min(buyer.1).min(seller.1);
                    let profit = buyer.0.saturating_sub(seller.0) as u64 * amount as u64;
                    let distance = distance(0.0, seller.2) + distance(seller.2, buyer.2);
                    Income::new(profit, distance, 2)
                })
            }));
            let actual = find_best_trade_run(&offers, space).map(|x| x.income);
            assert_equally_good(expected, actual, &context);
            profitable += actual.is_some() as u32;

            let expected = best_income(&mut buyers.iter().map(|buyer| {
                let amount = space.min(buyer.1);
                Income::new(buyer.0 as u64 * amount as u64, distance(0.0, buyer.2), 1)
            }));
            let actual = find_best_sale(&offers, Entity::PLACEHOLDER, space).map(|x| x.income);
            assert_equally_good(expected, actual, &context);

            let highest_revenue = buyers.iter().map(|x| x.0 * space.min(x.1)).max();
            less_than_maximum_profit +=
                (expected.profit < highest_revenue.unwrap_or(0) as u64) as u32;
        }

        // It wouldn't be much of a test otherwise
        assert!(profitable > 1000, "{profitable}");
        assert!(
            less_than_maximum_profit > 1000,
            "{less_than_maximum_profit}"
        );
    }

    #[test]
    fn nobody_sells_to_themselves() {
        let offers = create_offers(&[(100, 10, 0.0), (60, 10, 0.0)], &[]);
        let sale = find_best_sale(&offers, offers.buyers[0].entity, 5).unwrap();
        assert_eq!(60 * 5, sale.income.profit);
        assert_eq!(offers.buyers[1].entity, Entity::from(sale.buyer));
    }
}
