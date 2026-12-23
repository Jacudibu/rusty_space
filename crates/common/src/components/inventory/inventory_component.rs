use crate::components::inventory::InventoryElement;
use crate::game_data::{ItemId, ItemManifest, RecipeData};
use crate::types::trade_intent::TradeIntent;
use bevy::log::error;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Component, warn};

/// A component for storing all kinds of items.
#[derive(Component)]
pub struct Inventory {
    /// Total storage capacity for this inventory
    capacity: u32,

    /// Space that's occupied by items which are inside our inventory right now
    used_space: u32,

    /// Space that isn't available for other items: The sum of [InventoryElement::occupied] * size for all items.
    /// Unlike [Self::used_space], this includes incoming goods and unused storage reservations.
    occupied_space: u32,

    /// Collection containing all items in this inventory.
    inventory: HashMap<ItemId, InventoryElement>,
}

impl Inventory {
    pub fn new(capacity: u32) -> Self {
        Self {
            capacity,
            used_space: 0,
            occupied_space: 0,
            inventory: HashMap::new(),
        }
    }

    #[inline]
    pub fn inventory(&self) -> &HashMap<ItemId, InventoryElement> {
        &self.inventory
    }

    /// The space taken up by stored items, incoming items and storage reservations.
    #[inline]
    pub fn total_used_space(&self) -> u32 {
        self.occupied_space
    }

    /// Calculates how many items with the size of the provided [item_id] still fit into this inventory.
    /// Takes free space which is already reserved for this specific item into account.
    #[inline]
    pub fn remaining_space_for(&self, item_id: &ItemId, item_manifest: &ItemManifest) -> u32 {
        let unused_reservation = self
            .inventory
            .get(item_id)
            .map_or(0, InventoryElement::unused_reservation);

        self.remaining_space() / item_manifest[item_id].size + unused_reservation
    }

    /// The space that's neither used nor reserved for anything.
    #[inline]
    pub fn remaining_space(&self) -> u32 {
        self.capacity.saturating_sub(self.occupied_space)
    }

    /// The percentage of used storage space.
    pub fn ratio(&self) -> f32 {
        self.total_used_space() as f32 / self.capacity as f32
    }

    pub fn get(&self, item_id: &ItemId) -> Option<&InventoryElement> {
        self.inventory.get(item_id)
    }

    /// Every change to an [InventoryElement] needs to go through this, so the space calculations always stay in sync.
    /// Creates a new entry for the item if there was none.
    fn modify(
        &mut self,
        item_id: ItemId,
        item_manifest: &ItemManifest,
        modification: impl FnOnce(&mut InventoryElement),
    ) {
        let size = item_manifest[item_id].size;
        let element = self.inventory.entry(item_id).or_default();

        self.used_space -= element.current * size;
        self.occupied_space -= element.occupied() * size;

        modification(element);

        self.used_space += element.current * size;
        self.occupied_space += element.occupied() * size;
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
                element.total -= amount;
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
                element.total -= amount;
            }
            TradeIntent::Sell => {
                element.planned_selling -= amount;
                element.total += amount;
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
        self.inventory.get(item_id).map_or(0, |x| x.total)
    }

    /// Permanently reserves additional storage space for something that's produced by the owner of this inventory.
    pub fn add_production_reservation(
        &mut self,
        item_id: &ItemId,
        amount: u32,
        item_manifest: &ItemManifest,
    ) {
        self.modify(*item_id, item_manifest, |element| {
            element.reserved_production += amount
        });
    }

    /// Permanently reserves additional storage space for something that's traded by the owner of this inventory.
    pub fn add_purchase_reservation(
        &mut self,
        item_id: &ItemId,
        amount: u32,
        item_manifest: &ItemManifest,
    ) {
        self.modify(*item_id, item_manifest, |element| {
            element.reserved_buying += amount
        });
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
    /// Products with a production reservation may never exceed it, otherwise they'd block the storage for the ingredients.
    pub fn has_enough_storage_for_yields(
        &self,
        item_recipe: &RecipeData,
        item_manifest: &ItemManifest,
    ) -> bool {
        item_recipe.output.iter().all(|output| {
            let is_within_reservation = self.inventory.get(&output.item_id).is_none_or(|x| {
                x.reserved_production == 0
                    || x.current + x.planned_incoming + output.amount <= x.reserved_production
            });

            is_within_reservation
                && self.remaining_space_for(&output.item_id, item_manifest) >= output.amount
        })
    }

    /// Reserves storage space for queued production yields.
    pub fn reserve_storage_space_for_production_yield(
        &mut self,
        item_recipe: &RecipeData,
        item_manifest: &ItemManifest,
    ) {
        for output in &item_recipe.output {
            self.modify(output.item_id, item_manifest, |element| {
                element.add_incoming(output.amount)
            });
        }
    }

    /// Adds the output materials for a recipe to this inventory and removes their storage reservation.
    pub fn finish_production(&mut self, item_recipe: &RecipeData, item_manifest: &ItemManifest) {
        for output in &item_recipe.output {
            self.modify(output.item_id, item_manifest, |element| {
                element.current += output.amount;
                element.planned_incoming -= output.amount;
            });
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::create_id_constants;
    use crate::game_data::{RawItemData, RawItemManifest, RecipeElement, RecipeId};
    use bevy::MinimalPlugins;
    use bevy::app::App;
    use bevy::prelude::{AssetApp, AssetPlugin, Image};
    use leafwing_manifest::manifest::Manifest;
    use rstest::{fixture, rstest};

    create_id_constants!(ItemId, ITEM_WITH_SIZE_1);
    create_id_constants!(ItemId, ITEM_WITH_SIZE_2);
    create_id_constants!(ItemId, ITEM_WITH_SIZE_25);
    create_id_constants!(ItemId, ITEM_WITH_SIZE_26);

    fn create_item(name: &str, size: u32) -> RawItemData {
        RawItemData {
            name: name.into(),
            icon: Default::default(),
            price_min: 10,
            price_max: 20,
            size,
        }
    }

    #[fixture]
    #[once]
    fn item_manifest() -> ItemManifest {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(AssetPlugin::default());
        app.init_asset::<Image>();

        let world = app.world_mut();
        ItemManifest::from_raw_manifest(
            RawItemManifest {
                items: vec![
                    create_item(ITEM_WITH_SIZE_1_NAME, 1),
                    create_item(ITEM_WITH_SIZE_2_NAME, 2),
                    create_item(ITEM_WITH_SIZE_25_NAME, 25),
                    create_item(ITEM_WITH_SIZE_26_NAME, 26),
                ],
            },
            world,
        )
        .unwrap()
    }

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

    fn recipe(item_id: ItemId, amount: u32) -> RecipeData {
        RecipeData {
            id: RecipeId::from_name("test"),
            name: "test".into(),
            duration: 1,
            input: Vec::new(),
            output: vec![RecipeElement { item_id, amount }],
        }
    }

    #[rstest]
    fn production_yields_use_storage_space(item_manifest: &ItemManifest) {
        let recipe = recipe(ITEM_WITH_SIZE_2_ID, 5);
        let mut inventory = Inventory::new(25);

        inventory.reserve_storage_space_for_production_yield(&recipe, item_manifest);
        assert_eq!(0, inventory.used_space);
        assert_eq!(10, inventory.total_used_space());

        inventory.finish_production(&recipe, item_manifest);
        assert_eq!(10, inventory.used_space);
        assert_eq!(10, inventory.total_used_space());

        // This used to underflow, as finishing production never increased the used space.
        inventory.remove_item(ITEM_WITH_SIZE_2_ID, 5, item_manifest);
        assert_eq!(0, inventory.used_space);
        assert_eq!(0, inventory.total_used_space());
    }

    #[rstest]
    fn stored_items_fill_up_their_reservation(item_manifest: &ItemManifest) {
        let mut inventory = Inventory::new(25);
        inventory.add_production_reservation(&ITEM_WITH_SIZE_2_ID, 10, item_manifest);
        assert_eq!(20, inventory.total_used_space());
        assert_eq!(
            5,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_1_ID, item_manifest)
        );
        assert_eq!(
            12,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_2_ID, item_manifest)
        );

        inventory.add_item(ITEM_WITH_SIZE_2_ID, 10, item_manifest);
        assert_eq!(20, inventory.total_used_space());
        assert_eq!(
            2,
            inventory.remaining_space_for(&ITEM_WITH_SIZE_2_ID, item_manifest)
        );
    }

    #[rstest]
    fn yields_may_not_exceed_their_reservation(item_manifest: &ItemManifest) {
        let recipe = recipe(ITEM_WITH_SIZE_2_ID, 5);
        let mut inventory = Inventory::new(1000);
        inventory.add_production_reservation(&ITEM_WITH_SIZE_2_ID, 9, item_manifest);

        assert!(inventory.has_enough_storage_for_yields(&recipe, item_manifest));
        inventory.reserve_storage_space_for_production_yield(&recipe, item_manifest);
        assert!(!inventory.has_enough_storage_for_yields(&recipe, item_manifest));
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
        assert_eq!(5, element.total);
        assert_eq!(0, element.planned_incoming);
        assert_eq!(0, element.planned_selling);
        assert_eq!(10, inventory.total_used_space());
    }
}
