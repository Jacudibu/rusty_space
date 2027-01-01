use crate::CargoSpace;
use crate::InventoryElement;
use crate::TradeIntent;
use bevy::log::error;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Component, warn};
use game_data::{BayKind, ItemId, ItemManifest, RecipeData};
use std::collections::BTreeMap;

/// A component for storing all kinds of items.
#[derive(Component)]
pub struct Inventory {
    /// Total storage capacity for this inventory
    capacity: CargoSpace,

    /// Space that's occupied by items which are inside our inventory right now
    used_space: u32,

    /// Space that isn't available for other items: The sum of [InventoryElement::occupied] * size for all items.
    /// Unlike [Self::used_space], this includes incoming goods.
    /// Everything is counted as part of its preferred bay, even if that one is too small for it.
    occupied_space: CargoSpace,

    /// What the ship carries for its own use. Nobody sells that on their own.
    own_supplies: Option<(ItemId, u32)>,

    /// Collection containing all items in this inventory.
    inventory: HashMap<ItemId, InventoryElement>,
}

impl Inventory {
    pub fn new(capacity: impl Into<CargoSpace>) -> Self {
        Self {
            capacity: capacity.into(),
            used_space: 0,
            occupied_space: CargoSpace::default(),
            own_supplies: None,
            inventory: HashMap::new(),
        }
    }

    #[inline]
    pub fn inventory(&self) -> &HashMap<ItemId, InventoryElement> {
        &self.inventory
    }

    /// The total amount of storage space, no matter whether it's in use.
    #[inline]
    pub fn capacity(&self) -> u32 {
        self.capacity.total()
    }

    /// The space inside of these bays, and how much of it is in use. Ore and gas only use up space that's meant for everything
    /// once their own bays are full.
    pub fn usage_of(&self, bay: BayKind) -> (u32, u32) {
        let capacity = self.capacity.of(bay);
        let used = match bay {
            BayKind::Everything => {
                let overflow = |x| {
                    self.occupied_space
                        .of(x)
                        .saturating_sub(self.capacity.of(x))
                };
                self.occupied_space.everything + overflow(BayKind::Ore) + overflow(BayKind::Gas)
            }
            bay => self.occupied_space.of(bay).min(capacity),
        };
        (used, capacity)
    }

    /// Changes the storage space that takes everything. Doesn't affect any items, even if there's not enough space for them anymore.
    /// Trade orders and storage limits depend on this, so they need to be updated afterwards.
    pub fn set_capacity(&mut self, capacity: u32) {
        self.capacity.everything = capacity;
    }

    /// The space taken up by stored and incoming items.
    #[inline]
    pub fn total_used_space(&self) -> u32 {
        self.occupied_space.total()
    }

    /// Calculates how many items with the size of the provided [item_id] still fit into this inventory.
    /// Never exceeds the storage limit of that item, if there is one.
    #[inline]
    pub fn remaining_space_for(&self, item_id: &ItemId, item_manifest: &ItemManifest) -> u32 {
        let remaining_until_limit = self
            .inventory
            .get(item_id)
            .map_or(u32::MAX, InventoryElement::remaining_until_limit);

        let item = &item_manifest[item_id];
        let space = match CargoSpace::preferred_bay_of(item) {
            BayKind::Everything => self.remaining_space(),
            bay => {
                let (used, capacity) = self.usage_of(bay);
                (capacity - used).saturating_add(self.remaining_space())
            }
        };
        (space / item.size).min(remaining_until_limit)
    }

    /// The space that's neither used nor needed for incoming items. Doesn't include any bays that are only made for some items.
    #[inline]
    pub fn remaining_space(&self) -> u32 {
        let (used, capacity) = self.usage_of(BayKind::Everything);
        capacity.saturating_sub(used)
    }

    /// The percentage of used storage space. If there isn't any, it's considered to be full.
    pub fn ratio(&self) -> f32 {
        if self.capacity() == 0 {
            return 1.0;
        }
        self.total_used_space() as f32 / self.capacity() as f32
    }

    pub fn get(&self, item_id: &ItemId) -> Option<&InventoryElement> {
        self.inventory.get(item_id)
    }

    /// The amount that's already in here, and hasn't been promised to anybody else.
    pub fn available_right_now(&self, item_id: &ItemId) -> u32 {
        let element = self.inventory.get(item_id);
        element.map_or(0, InventoryElement::available_right_now)
    }

    /// Every change to an [InventoryElement] needs to go through this, so the space calculations always stay in sync.
    /// Creates a new entry for the item if there was none.
    fn modify(
        &mut self,
        item_id: ItemId,
        item_manifest: &ItemManifest,
        modification: impl FnOnce(&mut InventoryElement),
    ) {
        let item = &item_manifest[item_id];
        let size = item.size;
        let occupied_space = self
            .occupied_space
            .of_mut(CargoSpace::preferred_bay_of(item));
        let element = self.inventory.entry(item_id).or_default();

        self.used_space -= element.current * size;
        *occupied_space -= element.occupied() * size;

        modification(element);

        self.used_space += element.current * size;
        *occupied_space += element.occupied() * size;
    }

    /// Plans an upcoming trade. Needs to be followed up by either [Self::complete_order] or [Self::cancel_order].
    pub fn create_order(
        &mut self,
        item_id: ItemId,
        intent: TradeIntent,
        amount: u32,
        item_manifest: &ItemManifest,
    ) {
        if intent == TradeIntent::Sell && self.amount_available_for_sale(&item_id) < amount {
            error!("Attempted to plan selling more items than there are inside this inventory!");
            return;
        }

        self.modify(item_id, item_manifest, |element| match intent {
            TradeIntent::Buy => element.add_incoming(amount),
            TradeIntent::Sell => {
                element.planned_selling += amount;
            }
        });
    }

    /// Reverts everything that has been changed by [Self::create_order].
    pub fn cancel_order(
        &mut self,
        item_id: ItemId,
        intent: TradeIntent,
        amount: u32,
        item_manifest: &ItemManifest,
    ) {
        if !self.has_order(&item_id, intent, amount) {
            error!("Attempted to cancel an order that doesn't exist!");
            return;
        }

        self.modify(item_id, item_manifest, |element| match intent {
            TradeIntent::Buy => {
                element.planned_incoming -= amount;
            }
            TradeIntent::Sell => {
                element.planned_selling -= amount;
            }
        });
    }

    /// Whether [Self::complete_order] may be called: The order needs to exist, and we need to own what we are selling.
    pub fn can_complete_order(&self, item_id: &ItemId, intent: TradeIntent, amount: u32) -> bool {
        self.has_order(item_id, intent, amount)
            && (intent == TradeIntent::Buy
                || self
                    .inventory
                    .get(item_id)
                    .is_some_and(|x| x.current >= amount))
    }

    fn has_order(&self, item_id: &ItemId, intent: TradeIntent, amount: u32) -> bool {
        self.inventory.get(item_id).is_some_and(|x| match intent {
            TradeIntent::Buy => x.planned_incoming >= amount,
            TradeIntent::Sell => x.planned_selling >= amount,
        })
    }

    pub fn complete_order(
        &mut self,
        item_id: ItemId,
        intent: TradeIntent,
        amount: u32,
        item_manifest: &ItemManifest,
    ) {
        if !self.can_complete_order(&item_id, intent, amount) {
            error!("Attempted to complete an order that doesn't exist!");
            return;
        }

        self.modify(item_id, item_manifest, |element| match intent {
            TradeIntent::Buy => {
                element.current += amount;
                element.planned_incoming -= amount;
            }
            TradeIntent::Sell => {
                element.current -= amount;
                element.planned_selling -= amount;
            }
        });
    }

    /// The amount which may still be sold once all the already planned trades are completed.
    pub fn amount_available_for_sale(&self, item_id: &ItemId) -> u32 {
        self.inventory
            .get(item_id)
            .map_or(0, InventoryElement::total)
    }

    /// Defines how much of an item is always kept, unless a player decides otherwise. There might be less than that in here.
    #[must_use]
    pub fn with_own_supplies(mut self, item_id: ItemId, amount: u32) -> Self {
        self.own_supplies = Some((item_id, amount));
        self
    }

    /// Same as [Self::amount_available_for_sale], but without what's needed on board.
    pub fn surplus(&self, item_id: &ItemId) -> u32 {
        let kept = self.own_supplies.filter(|(id, _)| id == item_id);
        let kept = kept.map_or(0, |(_, amount)| amount);
        self.amount_available_for_sale(item_id).saturating_sub(kept)
    }

    /// Defines how much of each item should be stored in here at most. Replaces all previous limits.
    /// Items which are already stored or on their way aren't affected.
    pub fn set_storage_limits(&mut self, limits: &BTreeMap<ItemId, u32>) {
        for (item_id, element) in &mut self.inventory {
            element.storage_limit = limits.get(item_id).copied();
        }
        for (item_id, limit) in limits {
            self.inventory.entry(*item_id).or_default().storage_limit = Some(*limit);
        }
    }

    /// Adds an item to the inventory, creating a new entry if one didn't already exist.
    pub fn add_item(&mut self, item: ItemId, amount: u32, item_manifest: &ItemManifest) {
        self.modify(item, item_manifest, |element| element.add(amount));
    }

    /// Removes a specific item from the inventory.
    pub fn remove_item(&mut self, item: ItemId, amount: u32, item_manifest: &ItemManifest) {
        if !self.inventory.contains_key(&item) {
            warn!(
                "inventory entry did not exist when requesting removal for item {}!",
                item_manifest[item].name
            );
            return;
        };

        // TODO: Maybe delete the entry if it's now at 0? I guess in 90% of all cases they'd get re-added again fairly soonish
        self.modify(item, item_manifest, |element| element.remove(amount));
    }

    /// Tests whether there is enough storage space for all yields of a production run.
    pub fn has_enough_storage_for_yields(
        &self,
        recipe: &RecipeData,
        item_manifest: &ItemManifest,
    ) -> bool {
        let required_space: u32 = recipe
            .output
            .iter()
            .map(|x| x.amount * item_manifest[x.item_id].size)
            .sum();

        required_space <= self.remaining_space()
            && recipe
                .output
                .iter()
                .all(|x| self.remaining_space_for(&x.item_id, item_manifest) >= x.amount)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use game_data::RecipeElement;
    use rstest::rstest;

    #[rstest]
    fn add_item(item_manifest: &ItemManifest) {
        let mut inventory = Inventory::new(25);
        assert_eq!(0.0, inventory.ratio());

        inventory.add_item(ITEM_WITH_SIZE_1_ID, 5, item_manifest);
        assert_eq!(5, inventory.used_space);
        assert_eq!(5, inventory.get(&ITEM_WITH_SIZE_1_ID).unwrap().current);

        inventory.add_item(ITEM_WITH_SIZE_2_ID, 10, item_manifest);
        assert_eq!(25, inventory.used_space);
        assert_eq!(10, inventory.get(&ITEM_WITH_SIZE_2_ID).unwrap().current);

        assert_eq!(1.0, inventory.ratio());
    }

    #[rstest]
    #[case(25, ITEM_WITH_SIZE_1_ID)]
    #[case(12, ITEM_WITH_SIZE_2_ID)]
    #[case(1, ITEM_WITH_SIZE_25_ID)]
    #[case(0, ITEM_WITH_SIZE_26_ID)]
    fn remaining_space_for(
        item_manifest: &ItemManifest,
        #[case] expected_result: u32,
        #[case] id: ItemId,
    ) {
        let inventory = Inventory::new(25);
        assert_eq!(
            expected_result,
            inventory.remaining_space_for(&id, item_manifest)
        );
    }

    /// Ore has a size of 10, everything else has a size of 1.
    #[rstest]
    #[case::empty(0, 0, 7, 25)]
    #[case::ore_bay_is_filled_first(5, 0, 2, 25)]
    #[case::the_rest_goes_into_the_hold(6, 0, 1, 15)]
    #[case::full(7, 5, 0, 0)]
    #[case::hold_is_full(0, 25, 5, 0)]
    #[case::nobody_wastes_parts_of_the_hold(5, 16, 0, 9)]
    fn ore_bays(
        item_manifest: &ItemManifest,
        #[case] ore: u32,
        #[case] others: u32,
        #[case] space_for_ore: u32,
        #[case] space_for_others: u32,
    ) {
        let capacity = CargoSpace {
            everything: 25,
            ore: 50,
            gas: 0,
        };
        let mut inventory = Inventory::new(capacity);
        assert_eq!(75, inventory.capacity());
        inventory.add_item(ORE_ID, ore, item_manifest);
        inventory.create_order(ITEM_WITH_SIZE_1_ID, TradeIntent::Buy, others, item_manifest);

        let space_for = |id| inventory.remaining_space_for(&id, item_manifest);
        assert_eq!(space_for_ore, space_for(ORE_ID));
        assert_eq!(space_for_others, space_for(ITEM_WITH_SIZE_1_ID));
        assert_eq!(space_for_others, inventory.remaining_space());
        assert_eq!(ore * 10 + others, inventory.total_used_space());
        assert_eq!(((ore * 10).min(50), 50), inventory.usage_of(BayKind::Ore));
        assert_eq!((0, 0), inventory.usage_of(BayKind::Gas));
        let used = others + (ore * 10).saturating_sub(50);
        assert_eq!((used, 25), inventory.usage_of(BayKind::Everything));
    }

    #[rstest]
    #[case::nothing_left(5, 0)]
    #[case::not_even_enough(3, 0)]
    #[case::cargo(12, 7)]
    fn own_supplies_are_kept(
        item_manifest: &ItemManifest,
        #[case] stored: u32,
        #[case] surplus: u32,
    ) {
        let mut inventory = Inventory::new(25).with_own_supplies(ITEM_WITH_SIZE_1_ID, 5);
        for item in [ITEM_WITH_SIZE_1_ID, ITEM_WITH_SIZE_2_ID] {
            inventory.add_item(item, stored, item_manifest);
        }
        assert_eq!(surplus, inventory.surplus(&ITEM_WITH_SIZE_1_ID));
        assert_eq!(stored, inventory.surplus(&ITEM_WITH_SIZE_2_ID));
    }

    #[rstest]
    fn gas_does_not_fit_into_ore_bays(item_manifest: &ItemManifest) {
        let capacity = CargoSpace {
            everything: 0,
            ore: 50,
            gas: 20,
        };
        let inventory = Inventory::new(capacity);
        assert_eq!(2, inventory.remaining_space_for(&GAS_ID, item_manifest));
        assert_eq!(5, inventory.remaining_space_for(&ORE_ID, item_manifest));
        let anything_else = inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest);
        assert_eq!(0, anything_else);
    }

    fn recipe(output: &[(ItemId, u32)]) -> RecipeData {
        RecipeData {
            name: "test".into(),
            duration: 1,
            input: Vec::new(),
            output: output
                .iter()
                .map(|(item_id, amount)| RecipeElement {
                    item_id: *item_id,
                    amount: *amount,
                })
                .collect(),
        }
    }

    #[rstest]
    #[case::enough_space(25, None, true)]
    #[case::not_enough_space(9, None, false)]
    #[case::below_limit(25, Some(5), true)]
    #[case::exceeding_limit(25, Some(4), false)]
    fn has_enough_storage_for_yields(
        item_manifest: &ItemManifest,
        #[case] capacity: u32,
        #[case] limit: Option<u32>,
        #[case] expected: bool,
    ) {
        let mut inventory = Inventory::new(capacity);
        if let Some(limit) = limit {
            inventory.set_storage_limits(&[(ITEM_WITH_SIZE_2_ID, limit)].into());
        }

        let recipe = recipe(&[(ITEM_WITH_SIZE_2_ID, 5)]);
        assert_eq!(
            expected,
            inventory.has_enough_storage_for_yields(&recipe, item_manifest)
        );
    }

    /// Both yields would fit on their own.
    #[rstest]
    fn yields_share_the_available_space(item_manifest: &ItemManifest) {
        let recipe = recipe(&[(ITEM_WITH_SIZE_1_ID, 6), (ITEM_WITH_SIZE_2_ID, 3)]);
        assert!(!Inventory::new(11).has_enough_storage_for_yields(&recipe, item_manifest));
        assert!(Inventory::new(12).has_enough_storage_for_yields(&recipe, item_manifest));
    }

    #[rstest]
    fn storage_limits_do_not_block_any_space(item_manifest: &ItemManifest) {
        let mut inventory = Inventory::new(25);
        inventory.set_storage_limits(&[(ITEM_WITH_SIZE_2_ID, 10)].into());
        assert_eq!(0, inventory.total_used_space());
        assert_eq!(
            25,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );

        inventory.add_item(ITEM_WITH_SIZE_2_ID, 4, item_manifest);
        assert_eq!(
            6,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_2_ID, item_manifest)
        );

        inventory.create_order(ITEM_WITH_SIZE_2_ID, TradeIntent::Buy, 6, item_manifest);
        assert_eq!(
            0,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_2_ID, item_manifest)
        );
    }

    #[rstest]
    fn new_storage_limits_replace_previous_ones(item_manifest: &ItemManifest) {
        let mut inventory = Inventory::new(25);
        inventory.add_item(ITEM_WITH_SIZE_1_ID, 5, item_manifest);
        inventory.set_storage_limits(&[(ITEM_WITH_SIZE_1_ID, 3)].into());
        assert_eq!(
            0,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );

        inventory.set_storage_limits(&[(ITEM_WITH_SIZE_2_ID, 3)].into());
        assert_eq!(
            20,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );
    }

    #[rstest]
    #[case(TradeIntent::Buy)]
    #[case(TradeIntent::Sell)]
    fn cancelling_an_order_reverts_its_creation(
        item_manifest: &ItemManifest,
        #[case] intent: TradeIntent,
    ) {
        let mut inventory = Inventory::new(25);
        inventory.add_item(ITEM_WITH_SIZE_2_ID, 5, item_manifest);

        inventory.create_order(ITEM_WITH_SIZE_2_ID, intent, 3, item_manifest);
        assert_ne!(5, inventory.amount_available_for_sale(&ITEM_WITH_SIZE_2_ID));

        inventory.cancel_order(ITEM_WITH_SIZE_2_ID, intent, 3, item_manifest);
        let element = inventory.get(&ITEM_WITH_SIZE_2_ID).unwrap();
        assert_eq!(5, element.current);
        assert_eq!(5, element.total());
        assert_eq!(0, element.planned_incoming);
        assert_eq!(0, element.planned_selling);
        assert_eq!(10, inventory.total_used_space());
    }
}
