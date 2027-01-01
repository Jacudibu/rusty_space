//! Everything that's necessary to move items from one inventory to another, no matter whether ships have to dock for that.

use crate::task_creation::TaskCreationErrorReason;
use crate::task_plan::TaskPlan;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{BevyError, Entity, Or, Query, Res, With};
use common::components::{CargoCrate, ClosedGate, ConstructionSite, Generator, Wreck};
use common::constants::BevyResult;
use common::types::entity_wrappers::{ShipEntity, TypedEntity};
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeIntent, TradeOrder};
use game_data::{ItemId, ItemManifest};

/// These don't want anything that isn't part of their [BuyOrders]. For a [Wreck], that's nothing at all.
type OnlyAcceptsDemand = Or<(
    With<ConstructionSite>,
    With<Generator>,
    With<ClosedGate>,
    With<Wreck>,
)>;

/// Tells how much could be loaded and unloaded before anyone asks a ship to do it.
///
/// It's always about what the ship wants to do: `Buy` means that it gets something from its target.
#[derive(SystemParam)]
pub struct ExchangeLimits<'w, 's> {
    item_manifest: Res<'w, ItemManifest>,
    inventories: Query<'w, 's, &'static Inventory>,
    demands: Query<'w, 's, &'static BuyOrders, OnlyAcceptsDemand>,
}

impl ExchangeLimits<'_, '_> {
    /// Everything that might be inside of the inventory, in no particular order.
    pub fn items_of(&self, entity: impl Into<Entity>) -> impl Iterator<Item = ItemId> {
        let inventory = self.inventories.get(entity.into()).ok();
        inventory
            .into_iter()
            .flat_map(|x| x.inventory().keys().copied())
    }

    /// How much the ship is able to take in or to hand over after everything it has already planned.
    pub fn of_ship(&self, ship: ShipEntity, intent: TradeIntent, item_id: ItemId) -> u32 {
        let Ok(inventory) = self.inventories.get(ship.into()) else {
            return 0;
        };
        match intent {
            TradeIntent::Buy => inventory.remaining_space_for(&item_id, &self.item_manifest),
            TradeIntent::Sell => inventory.amount_available_for_sale(&item_id),
        }
    }

    /// How much is there for the ship to load, or how much space is left for its cargo.
    pub fn of_target(&self, target: TypedEntity, intent: TradeIntent, item_id: ItemId) -> u32 {
        let Ok(inventory) = self.inventories.get(target.into()) else {
            return 0;
        };
        let demand = self.demands.get(target.into()).ok();
        limit_of_target(inventory, demand, intent, item_id, &self.item_manifest)
    }

    /// How much of the requested amount would actually be exchanged.
    pub(crate) fn possible_amount(
        &self,
        ship: ShipEntity,
        target: TypedEntity,
        data: &ExchangeWareData,
    ) -> u32 {
        let (intent, item_id) = (data.intent(), data.item_id());
        data.amount()
            .min(self.of_ship(ship, intent, item_id))
            .min(self.of_target(target, intent, item_id))
    }
}

/// See [ExchangeLimits::of_target].
///
/// Construction sites have an infinite amount of space, but whatever they don't need would be lost as soon as they're done.
/// Generators aren't interested in anything else than energy cells, and gates only want whatever opens them.
/// That's why these also have a `demand`, and don't accept anything else.
fn limit_of_target(
    inventory: &Inventory,
    demand: Option<&BuyOrders>,
    intent: TradeIntent,
    item_id: ItemId,
    item_manifest: &ItemManifest,
) -> u32 {
    match intent {
        // We can't rely on whatever our trading partner is going to produce or purchase in the future.
        TradeIntent::Buy => inventory
            .get(&item_id)
            .map_or(0, |x| x.available_right_now()),
        TradeIntent::Sell => {
            let demand = demand.map_or(u32::MAX, |x| {
                x.orders().get(&item_id).map_or(0, |x| x.amount)
            });
            inventory
                .remaining_space_for(&item_id, item_manifest)
                .min(demand)
        }
    }
}

/// Everything that's needed to keep inventories and the orders depending on them in sync.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct InventoryParams<'w, 's> {
    pub item_manifest: Res<'w, ItemManifest>,
    pub inventories: Query<'w, 's, &'static mut Inventory>,
    pub buy_orders: Query<'w, 's, &'static mut BuyOrders>,
    pub sell_orders: Query<'w, 's, &'static mut SellOrders>,
    demanding: Query<'w, 's, (), OnlyAcceptsDemand>,
    free_for_everyone: Query<'w, 's, (), Or<(With<CargoCrate>, With<Wreck>)>>,
}

impl InventoryParams<'_, '_> {
    /// Reduces the amount to what's still possible at this point of the plan. Someone else might have been faster.
    pub fn limit_exchange(
        &self,
        plan: &TaskPlan,
        target: TypedEntity,
        data: &ExchangeWareData,
    ) -> Result<ExchangeWareData, BevyError> {
        let (intent, item_id) = (data.intent(), data.item_id());
        let limit_of_ship = match intent {
            TradeIntent::Buy => {
                let ship = self.inventories.get(plan.ship().into());
                let ship =
                    ship.map_err(|_| plan.error(TaskCreationErrorReason::OwnEntityNotFound))?;
                ship.remaining_space_for(&item_id, &self.item_manifest)
            }
            TradeIntent::Sell => self.amount_available_for_sale(plan, item_id)?,
        };
        let demand = self.buy_orders.get(target.into()).ok();
        let limit_of_target = limit_of_target(
            self.inventories
                .get(target.into())
                .map_err(|_| plan.error(TaskCreationErrorReason::TargetNotFound))?,
            demand.filter(|_| self.demanding.contains(target.into())),
            intent,
            item_id,
            &self.item_manifest,
        );

        let amount = data.amount().min(limit_of_ship).min(limit_of_target);
        if amount == 0 {
            return Err(plan.error(TaskCreationErrorReason::NothingToExchange));
        }
        Ok(ExchangeWareData::new(intent, item_id, amount))
    }

    /// Previous tasks within the queue of the ship might have to pick these up first.
    pub fn amount_available_for_sale(
        &self,
        plan: &TaskPlan,
        item_id: ItemId,
    ) -> Result<u32, BevyError> {
        let inventory = self.inventories.get(plan.ship().into());
        let inventory =
            inventory.map_err(|_| plan.error(TaskCreationErrorReason::OwnEntityNotFound))?;
        Ok(plan.amount_available_for_sale(inventory, item_id))
    }

    /// Reserves everything that's going to be exchanged, so nobody else is able to plan with it.
    pub fn create_orders(
        &mut self,
        ship: ShipEntity,
        target: TypedEntity,
        data: &ExchangeWareData,
    ) {
        self.modify_both(ship, target, data, |inventory, intent, item_manifest| {
            inventory.create_order(data.item_id(), intent, data.amount(), item_manifest)
        });
    }

    /// Moves everything that has been reserved from one side to the other. Nothing changes if that's not possible.
    pub fn complete_orders(
        &mut self,
        ship: ShipEntity,
        target: TypedEntity,
        data: &ExchangeWareData,
    ) -> BevyResult {
        let intent = data.intent();
        let inventories = self.inventories.get_many([ship.into(), target.into()]);
        let is_possible = inventories.is_ok_and(|[this, other]| {
            this.can_complete_order(&data.item_id(), intent, data.amount())
                && other.can_complete_order(&data.item_id(), intent.inverted(), data.amount())
        });
        if !is_possible {
            return Err("The items for this trade are not available".into());
        }

        self.modify_both(ship, target, data, |inventory, intent, item_manifest| {
            inventory.complete_order(data.item_id(), intent, data.amount(), item_manifest)
        });
        Ok(())
    }

    pub fn cancel_orders(
        &mut self,
        ship: ShipEntity,
        target: TypedEntity,
        data: &ExchangeWareData,
    ) {
        self.modify_both(ship, target, data, |inventory, intent, item_manifest| {
            inventory.cancel_order(data.item_id(), intent, data.amount(), item_manifest)
        });
    }

    /// Applies the provided change to the inventories of both trading partners, as long as they still exist.
    fn modify_both(
        &mut self,
        ship: ShipEntity,
        target: TypedEntity,
        data: &ExchangeWareData,
        modification: impl Fn(&mut Inventory, TradeIntent, &ItemManifest),
    ) {
        let intent = data.intent();
        for (entity, intent) in [
            (Entity::from(ship), intent),
            (Entity::from(target), intent.inverted()),
        ] {
            self.modify(entity, |inventory, item_manifest| {
                modification(inventory, intent, item_manifest)
            });
        }
    }

    /// Applies the provided change to an inventory if it still exists, and updates everything that depends on it.
    pub fn modify(
        &mut self,
        entity: Entity,
        modification: impl FnOnce(&mut Inventory, &ItemManifest),
    ) {
        let Ok(mut inventory) = self.inventories.get_mut(entity) else {
            return;
        };

        modification(&mut inventory, &self.item_manifest);

        if let Ok(mut buy_orders) = self.buy_orders.get_mut(entity) {
            buy_orders.update(&inventory, &self.item_manifest);
        }
        if let Ok(mut sell_orders) = self.sell_orders.get_mut(entity) {
            if self.free_for_everyone.contains(entity) {
                sell_orders.give_away(&inventory, &self.item_manifest);
            } else {
                sell_orders.update(&inventory, &self.item_manifest);
            }
        }
    }
}
