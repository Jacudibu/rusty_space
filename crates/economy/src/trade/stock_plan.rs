use crate::{
    BuyOrderData, BuyOrders, Inventory, PriceSetting, SellOrderData, SellOrders, TradeOrder,
};
use game_data::{ItemId, ItemManifest, RecipeData, RecipeElement};
use std::collections::BTreeMap;

/// How an entity is using one of the items inside its storage.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StockUsage {
    /// It's needed, but has to be supplied by someone else.
    Buy,
    /// It's produced, but there's no need for it.
    Sell,
    /// There's some production, but not enough to satisfy our own demand.
    BuyMissing,
    /// We need it ourselves, but production exceeds our demand.
    SellSurplus,
    /// We need it from time to time, but nobody knows whether there's going to be enough of it or way too much.
    Balance,
    /// Production and demand cancel each other out, so there's nothing to trade.
    Internal,
}

/// Describes which items should be stored, and which of those should be traded.
/// The available storage space is evenly split between all of them, except for what's only bought for the workers.
#[derive(Default, Debug)]
pub struct StockPlan {
    items: BTreeMap<ItemId, StockUsage>,
    /// Everything that nobody but the workers needs in here, and how much of it should be in stock.
    supplies: BTreeMap<ItemId, u32>,
}

impl StockPlan {
    /// Creates a plan which just buys and sells the provided items, no matter whether they are needed.
    pub fn from_trades(
        buys: impl IntoIterator<Item = ItemId>,
        sells: impl IntoIterator<Item = ItemId>,
    ) -> Self {
        let buys = buys.into_iter().map(|x| (x, StockUsage::Buy));
        let sells = sells.into_iter().map(|x| (x, StockUsage::Sell));
        Self {
            items: buys.chain(sells).collect(),
            supplies: BTreeMap::new(),
        }
    }

    pub fn get(&self, item_id: &ItemId) -> Option<StockUsage> {
        self.items.get(item_id).copied()
    }

    pub fn items(&self) -> impl Iterator<Item = (ItemId, StockUsage)> {
        self.items.iter().map(|(id, usage)| (*id, *usage))
    }

    /// Whether this is only bought for the workers.
    pub fn is_supply(&self, item_id: &ItemId) -> bool {
        self.get(item_id) == Some(StockUsage::Buy) && self.supplies.contains_key(item_id)
    }

    /// The amount of items which may be stored for each of the items within this plan.
    pub fn storage_share(&self, item_id: &ItemId, capacity: u32, items: &ItemManifest) -> u32 {
        // Supplies never get more space than they would if everything was treated the same
        let even_share = capacity / self.items.len().max(1) as u32;
        let supply_share = |id: &ItemId| self.supplies[id].min(even_share / items[*id].size);
        if self.is_supply(item_id) {
            return supply_share(item_id);
        }

        let supplies = self.supplies.keys().filter(|x| self.is_supply(x));
        let space_for_supplies: u32 = supplies
            .clone()
            .map(|x| supply_share(x) * items[*x].size)
            .sum();
        let other_items = self.items.len() - supplies.count();
        let space = capacity.saturating_sub(space_for_supplies);
        space / other_items.max(1) as u32 / items[item_id].size
    }

    /// Creates some initial stock for new entities: Lots of products, but only a few materials, and no supplies.
    /// If everything was filled equally, buyers and sellers would ask for the same price, and nobody would be interested in trading.
    pub fn mock_stock(
        &self,
        capacity: u32,
        items: &ItemManifest,
    ) -> impl Iterator<Item = (ItemId, u32)> {
        let items_to_trade = self.items().filter(|(id, _)| !self.is_supply(id));
        items_to_trade.map(move |(item_id, usage)| {
            let quarter = self.storage_share(&item_id, capacity, items) / 4;
            let amount = match usage {
                StockUsage::Buy | StockUsage::BuyMissing => quarter,
                StockUsage::Internal | StockUsage::Balance => quarter * 2,
                StockUsage::Sell | StockUsage::SellSurplus => quarter * 3,
            };
            (item_id, amount)
        })
    }

    /// Limits how much of each item gets stored. Limits from previous plans are replaced.
    pub fn limit_storage(&self, inventory: &mut Inventory, items: &ItemManifest) {
        let limits = self
            .items()
            .map(|(id, _)| (id, self.storage_share(&id, inventory.capacity(), items)))
            .collect();
        inventory.set_storage_limits(&limits);
    }

    /// Limits how much of each item gets stored, and creates the orders for everything that's traded.
    /// Limits from previous plans are replaced.
    pub fn apply(
        &self,
        inventory: &mut Inventory,
        items: &ItemManifest,
    ) -> (BuyOrders, SellOrders) {
        let mut buys = Vec::new();
        let mut sells = Vec::new();

        for (item_id, usage) in self.items() {
            let share = self.storage_share(&item_id, inventory.capacity(), items);
            let price_setting = PriceSetting::Dynamic(items[item_id].price);

            // Items which are both produced and consumed leave some space for our own production, and keep a buffer for our own demand.
            // Workers don't need a lot, so whoever makes something for them is able to sell it early on.
            let supply = self.supplies.get(&item_id).copied();
            let buffer = supply.unwrap_or(u32::MAX).min(share / 2);
            let (buy_up_to, keep_at_least) = match usage {
                StockUsage::Buy => (Some(share), None),
                StockUsage::Sell => (None, Some(0)),
                StockUsage::BuyMissing => (Some(buffer), None),
                StockUsage::SellSurplus => (None, Some(buffer)),
                StockUsage::Balance => (Some(buffer), Some(buffer)),
                StockUsage::Internal => (None, None),
            };

            if let Some(buy_up_to) = buy_up_to {
                buys.push((item_id, BuyOrderData::new(buy_up_to, price_setting)));
            }
            if let Some(keep_at_least) = keep_at_least {
                sells.push((item_id, SellOrderData::new(keep_at_least, price_setting)));
            }
        }

        self.limit_storage(inventory, items);

        let mut buys = BuyOrders::from_vec(buys);
        let mut sells = SellOrders::from_vec(sells);
        buys.update(inventory, items);
        sells.update(inventory, items);
        (buys, sells)
    }
}

/// Collects everything that's produced and consumed by an entity in order to figure out what it should trade.
#[derive(Default)]
pub struct ItemFlows {
    flows: BTreeMap<ItemId, ItemFlow>,
}

/// All rates are integers, so the order in which things are added up doesn't matter.
#[derive(Default)]
struct ItemFlow {
    produced: u64,
    consumed: u64,
    /// How much of what's consumed is only for the workers.
    consumed_by_workers: u64,
    /// How much of it the workers want to have in stock.
    supply: u32,
    /// Whether there might suddenly be lots of it.
    is_byproduct: bool,
}

impl ItemFlows {
    /// Items per this many milliseconds. High enough to not lose anything relevant to rounding.
    const RATE_PRECISION: u64 = 1_000_000_000;
    const MILLISECONDS_PER_MINUTE: u64 = 60_000;

    /// Adds production lines which are working on all the provided recipes, one after another.
    /// The speed is a percentage.
    pub fn add_production(&mut self, recipes: &[&RecipeData], production_lines: u32, speed: u32) {
        let duration: u64 = recipes.iter().map(|x| x.duration).sum();
        let rate = |element: &RecipeElement| {
            let amount = u64::from(element.amount) * u64::from(production_lines);
            amount * u64::from(speed) * Self::RATE_PRECISION / (duration * 100).max(1)
        };

        for recipe in recipes {
            for input in &recipe.input {
                self.flows.entry(input.item_id).or_default().consumed += rate(input);
            }
            for output in &recipe.output {
                self.flows.entry(output.item_id).or_default().produced += rate(output);
            }
        }
    }

    /// Adds materials which need to be in stock without being consumed on a regular basis.
    pub fn add_occasional_demand(&mut self, materials: &[RecipeElement]) {
        for material in materials {
            // Just the tiniest bit, any actual production should be able to handle that.
            self.flows.entry(material.item_id).or_default().consumed += 1;
        }
    }

    /// Adds something that shows up every now and then, without anybody being able to tell how much of it.
    pub fn add_byproduct(&mut self, item_id: ItemId) {
        self.flows.entry(item_id).or_default().is_byproduct = true;
    }

    /// Adds something that's used up by workers. Unless there's any other use for it, there's no need to store more than
    /// the given amount.
    pub fn add_supply(&mut self, item_id: ItemId, amount_per_minute: u32, amount_in_stock: u32) {
        let rate =
            u64::from(amount_per_minute) * Self::RATE_PRECISION / Self::MILLISECONDS_PER_MINUTE;
        let flow = self.flows.entry(item_id).or_default();
        flow.consumed += rate;
        flow.consumed_by_workers += rate;
        flow.supply += amount_in_stock;
    }
}

impl From<ItemFlows> for StockPlan {
    fn from(value: ItemFlows) -> Self {
        let get_usage = |flow: &ItemFlow| match (flow.produced, flow.consumed) {
            (0, 0) if flow.is_byproduct => StockUsage::Sell,
            (0, _) if flow.is_byproduct => StockUsage::Balance,
            (0, _) => StockUsage::Buy,
            (_, 0) => StockUsage::Sell,
            (produced, consumed) if produced < consumed => StockUsage::BuyMissing,
            (produced, consumed) if produced > consumed => StockUsage::SellSurplus,
            _ => StockUsage::Internal,
        };
        let is_supply =
            |flow: &ItemFlow| flow.supply > 0 && flow.consumed == flow.consumed_by_workers;

        let supplies = value.flows.iter().filter(|(_, flow)| is_supply(flow));
        Self {
            supplies: supplies.map(|(id, flow)| (*id, flow.supply)).collect(),
            items: value
                .flows
                .iter()
                .map(|(id, flow)| (*id, get_usage(flow)))
                .collect(),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use rstest::rstest;

    fn recipe(duration: u64, input: &[(ItemId, u32)], output: &[(ItemId, u32)]) -> RecipeData {
        let elements = |items: &[(ItemId, u32)]| {
            items
                .iter()
                .map(|(item_id, amount)| RecipeElement {
                    item_id: *item_id,
                    amount: *amount,
                })
                .collect()
        };

        RecipeData {
            name: "test".into(),
            duration,
            input: elements(input),
            output: elements(output),
        }
    }

    #[test]
    fn materials_are_bought_and_products_are_sold() {
        let mut flows = ItemFlows::default();
        let recipe = recipe(
            1000,
            &[(ITEM_WITH_SIZE_1_ID, 5)],
            &[(ITEM_WITH_SIZE_2_ID, 1)],
        );
        flows.add_production(&[&recipe], 1, 100);

        let plan = StockPlan::from(flows);
        assert_eq!(Some(StockUsage::Buy), plan.get(&ITEM_WITH_SIZE_1_ID));
        assert_eq!(Some(StockUsage::Sell), plan.get(&ITEM_WITH_SIZE_2_ID));
        assert_eq!(None, plan.get(&ITEM_WITH_SIZE_25_ID));
    }

    #[rstest]
    #[case::more_consumers(1, 2, StockUsage::BuyMissing)]
    #[case::more_producers(2, 1, StockUsage::SellSurplus)]
    #[case::balanced(2, 2, StockUsage::Internal)]
    fn intermediate_products_depend_on_the_amount_of_modules(
        #[case] producers: u32,
        #[case] consumers: u32,
        #[case] expected: StockUsage,
    ) {
        let mut flows = ItemFlows::default();
        // Same throughput, despite the different durations
        flows.add_production(
            &[&recipe(3000, &[], &[(ITEM_WITH_SIZE_2_ID, 9)])],
            producers,
            100,
        );
        flows.add_production(
            &[&recipe(1000, &[(ITEM_WITH_SIZE_2_ID, 3)], &[])],
            consumers,
            100,
        );

        let plan = StockPlan::from(flows);
        assert_eq!(Some(expected), plan.get(&ITEM_WITH_SIZE_2_ID));
    }

    #[rstest]
    #[case::slow(50, StockUsage::BuyMissing)]
    #[case::normal(100, StockUsage::Internal)]
    #[case::fast(200, StockUsage::SellSurplus)]
    fn intermediate_products_depend_on_the_speed(#[case] speed: u32, #[case] expected: StockUsage) {
        let mut flows = ItemFlows::default();
        flows.add_production(&[&recipe(1000, &[], &[(ITEM_WITH_SIZE_2_ID, 3)])], 1, speed);
        flows.add_production(&[&recipe(1000, &[(ITEM_WITH_SIZE_2_ID, 3)], &[])], 1, 100);

        let plan = StockPlan::from(flows);
        assert_eq!(Some(expected), plan.get(&ITEM_WITH_SIZE_2_ID));
    }

    /// Modules with multiple recipes split up their time.
    #[test]
    fn production_lines_alternate_between_their_recipes() {
        let mut flows = ItemFlows::default();
        flows.add_production(
            &[
                &recipe(1000, &[], &[(ITEM_WITH_SIZE_2_ID, 3)]),
                &recipe(1000, &[], &[(ITEM_WITH_SIZE_1_ID, 1)]),
            ],
            1,
            100,
        );
        flows.add_production(&[&recipe(1000, &[(ITEM_WITH_SIZE_2_ID, 2)], &[])], 1, 100);

        assert_eq!(
            Some(StockUsage::BuyMissing),
            StockPlan::from(flows).get(&ITEM_WITH_SIZE_2_ID)
        );
    }

    #[test]
    fn occasional_demand_is_bought_unless_it_is_produced() {
        let material = RecipeElement {
            item_id: ITEM_WITH_SIZE_2_ID,
            amount: 1000,
        };

        let mut flows = ItemFlows::default();
        flows.add_occasional_demand(&[material]);
        assert_eq!(
            Some(StockUsage::Buy),
            StockPlan::from(flows).get(&ITEM_WITH_SIZE_2_ID)
        );

        let mut flows = ItemFlows::default();
        flows.add_occasional_demand(&[material]);
        flows.add_production(
            &[&recipe(100_000, &[], &[(ITEM_WITH_SIZE_2_ID, 1)])],
            1,
            100,
        );
        assert_eq!(
            Some(StockUsage::SellSurplus),
            StockPlan::from(flows).get(&ITEM_WITH_SIZE_2_ID)
        );
    }

    #[rstest]
    #[case::nobody_needs_it(0, Some(StockUsage::Sell), None, Some(80))]
    #[case::also_in_demand(1, Some(StockUsage::Balance), None, Some(30))]
    fn byproducts_are_sold(
        item_manifest: &ItemManifest,
        #[case] demand: usize,
        #[case] expected: Option<StockUsage>,
        #[case] expected_to_buy: Option<u32>,
        #[case] expected_to_sell: Option<u32>,
    ) {
        let material = RecipeElement {
            item_id: ITEM_WITH_SIZE_1_ID,
            amount: 1,
        };
        let mut flows = ItemFlows::default();
        flows.add_byproduct(ITEM_WITH_SIZE_1_ID);
        flows.add_occasional_demand(&vec![material; demand]);
        let plan = StockPlan::from(flows);
        assert_eq!(expected, plan.get(&ITEM_WITH_SIZE_1_ID));

        let mut inventory = Inventory::new(100);
        inventory.add_item(ITEM_WITH_SIZE_1_ID, 80, item_manifest);
        let (buys, sells) = plan.apply(&mut inventory, item_manifest);
        let bought = buys.orders().get(&ITEM_WITH_SIZE_1_ID).map(|x| x.amount);
        assert_eq!(expected_to_buy, bought.filter(|x| *x > 0));
        let sold = sells.orders().get(&ITEM_WITH_SIZE_1_ID).map(|x| x.amount);
        assert_eq!(expected_to_sell, sold);
    }

    /// A station with two products, and workers who want something else.
    fn plan_with_supplies(amount_in_stock: u32) -> StockPlan {
        let mut flows = ItemFlows::default();
        let output = [(ITEM_WITH_SIZE_2_ID, 1), (ITEM_WITH_SIZE_25_ID, 1)];
        flows.add_production(&[&recipe(1000, &[], &output)], 1, 100);
        flows.add_supply(ITEM_WITH_SIZE_1_ID, 1, amount_in_stock);
        flows.into()
    }

    #[rstest]
    #[case::just_a_few(20, 20, 140)]
    #[case::too_many(1000, 100, 100)]
    fn supplies_do_not_need_a_lot_of_space(
        item_manifest: &ItemManifest,
        #[case] amount_in_stock: u32,
        #[case] expected_supplies: u32,
        #[case] expected_space_for_others: u32,
    ) {
        let plan = plan_with_supplies(amount_in_stock);
        assert_eq!(Some(StockUsage::Buy), plan.get(&ITEM_WITH_SIZE_1_ID));
        assert!(plan.is_supply(&ITEM_WITH_SIZE_1_ID));
        let share = |item| plan.storage_share(&item, 300, item_manifest);
        assert_eq!(expected_supplies, share(ITEM_WITH_SIZE_1_ID));
        assert_eq!(expected_space_for_others / 2, share(ITEM_WITH_SIZE_2_ID));
        assert_eq!(expected_space_for_others / 25, share(ITEM_WITH_SIZE_25_ID));

        // Nobody gets them for free
        let mut stock = plan.mock_stock(300, item_manifest);
        assert!(stock.all(|(item, _)| item != ITEM_WITH_SIZE_1_ID));
    }

    /// Whoever makes supplies shouldn't hoard half of a storage before the first one gets sold.
    #[rstest]
    #[case::sells_everything_else(1, None, Some(100 - 20))]
    #[case::buys_what_is_missing(100, Some(20), None)]
    fn own_supplies_are_kept_for_the_workers(
        item_manifest: &ItemManifest,
        #[case] consumed_per_minute: u32,
        #[case] expected_to_buy_if_empty: Option<u32>,
        #[case] expected_to_sell: Option<u32>,
    ) {
        let mut flows = ItemFlows::default();
        flows.add_production(&[&recipe(1000, &[], &[(ITEM_WITH_SIZE_1_ID, 1)])], 1, 100);
        flows.add_supply(ITEM_WITH_SIZE_1_ID, consumed_per_minute, 20);
        let plan = StockPlan::from(flows);

        let mut inventory = Inventory::new(300);
        let (buys, _) = plan.apply(&mut inventory, item_manifest);
        let bought = buys.orders().get(&ITEM_WITH_SIZE_1_ID).map(|x| x.amount);
        assert_eq!(expected_to_buy_if_empty, bought);

        inventory.add_item(ITEM_WITH_SIZE_1_ID, 100, item_manifest);
        let (_, sells) = plan.apply(&mut inventory, item_manifest);
        let sold = sells.orders().get(&ITEM_WITH_SIZE_1_ID).map(|x| x.amount);
        assert_eq!(expected_to_sell, sold);
    }

    /// Whatever is needed for production as well gets a regular share of the storage.
    #[rstest]
    #[case::ingredient(&[(ITEM_WITH_SIZE_1_ID, 1)], &[], StockUsage::Buy)]
    #[case::product(&[], &[(ITEM_WITH_SIZE_1_ID, 1)], StockUsage::SellSurplus)]
    #[case::too_few_products(&[], &[(ITEM_WITH_SIZE_2_ID, 1)], StockUsage::BuyMissing)]
    fn some_supplies_have_other_uses(
        item_manifest: &ItemManifest,
        #[case] input: &[(ItemId, u32)],
        #[case] output: &[(ItemId, u32)],
        #[case] expected: StockUsage,
    ) {
        let mut flows = ItemFlows::default();
        flows.add_production(&[&recipe(1000, input, output)], 1, 100);
        let item = input.iter().chain(output).next().unwrap().0;
        let per_minute = if expected == StockUsage::BuyMissing {
            100
        } else {
            1
        };
        flows.add_supply(item, per_minute, 20);
        let plan = StockPlan::from(flows);
        assert_eq!(Some(expected), plan.get(&item));
        assert!(!plan.is_supply(&item));
        let size = item_manifest[item].size;
        assert_eq!(300 / size, plan.storage_share(&item, 300, item_manifest));
    }

    #[rstest]
    fn storage_is_evenly_split_between_all_items(item_manifest: &ItemManifest) {
        let plan = StockPlan::from_trades([ITEM_WITH_SIZE_1_ID], [ITEM_WITH_SIZE_2_ID]);
        let mut inventory = Inventory::new(100);
        inventory.add_item(ITEM_WITH_SIZE_1_ID, 10, item_manifest);
        inventory.add_item(ITEM_WITH_SIZE_2_ID, 10, item_manifest);

        let (buys, sells) = plan.apply(&mut inventory, item_manifest);

        assert_eq!(1, buys.orders().len());
        assert_eq!(50 - 10, buys.orders()[&ITEM_WITH_SIZE_1_ID].amount);
        assert_eq!(1, sells.orders().len());
        assert_eq!(10, sells.orders()[&ITEM_WITH_SIZE_2_ID].amount);
        assert_eq!(
            40,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );
        assert_eq!(
            15,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_2_ID, item_manifest)
        );
    }

    #[rstest]
    #[case(StockUsage::Buy, Some(50), None)]
    #[case(StockUsage::BuyMissing, Some(25), None)]
    #[case(StockUsage::Sell, None, Some(50))]
    #[case(StockUsage::SellSurplus, None, Some(25))]
    #[case(StockUsage::Internal, None, None)]
    fn order_amounts_depend_on_usage(
        item_manifest: &ItemManifest,
        #[case] usage: StockUsage,
        #[case] expected_to_buy_if_empty: Option<u32>,
        #[case] expected_to_sell_if_full: Option<u32>,
    ) {
        let plan = StockPlan {
            items: [(ITEM_WITH_SIZE_2_ID, usage)].into(),
            supplies: BTreeMap::new(),
        };

        let mut inventory = Inventory::new(100);
        let (buys, _) = plan.apply(&mut inventory, item_manifest);
        let bought = buys.orders().get(&ITEM_WITH_SIZE_2_ID).map(|x| x.amount);
        assert_eq!(expected_to_buy_if_empty, bought);

        inventory.add_item(ITEM_WITH_SIZE_2_ID, 50, item_manifest);
        let (_, sells) = plan.apply(&mut inventory, item_manifest);
        let sold = sells.orders().get(&ITEM_WITH_SIZE_2_ID).map(|x| x.amount);
        assert_eq!(expected_to_sell_if_full, sold);
    }

    #[rstest]
    fn new_plans_replace_previous_limits(item_manifest: &ItemManifest) {
        let mut inventory = Inventory::new(100);

        StockPlan::from_trades([], [ITEM_WITH_SIZE_1_ID]).apply(&mut inventory, item_manifest);
        assert_eq!(
            100,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );

        StockPlan::from_trades([ITEM_WITH_SIZE_1_ID], [ITEM_WITH_SIZE_2_ID])
            .apply(&mut inventory, item_manifest);
        assert_eq!(
            50,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );
    }

    #[rstest]
    fn empty_plans_do_not_trade_anything(item_manifest: &ItemManifest) {
        let (buys, sells) = StockPlan::default().apply(&mut Inventory::new(100), item_manifest);
        assert!(buys.is_empty());
        assert!(sells.is_empty());
    }
}
