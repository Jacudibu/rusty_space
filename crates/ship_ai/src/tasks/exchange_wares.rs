use crate::task_creation::TaskCreationErrorReason;
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res, With};
use common::components::{BuyOrders, Inventory, IsDocked, SellOrders, TradeOrder};
use common::constants::BevyResult;
use common::events::InventoryUpdateForProductionMessage;
use common::events::task_events::{CancelledTaskState, InsertTaskIntoQueueCommand};
use common::game_data::ItemManifest;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::exchange_ware_data::ExchangeWareData;
use common::types::ship_tasks::ExchangeWares;
use common::types::trade_intent::TradeIntent;

/// Everything that's needed to keep inventories and the orders depending on them in sync.
#[derive(SystemParam)]
pub struct InventoryParams<'w, 's> {
    item_manifest: Res<'w, ItemManifest>,
    inventories: Query<'w, 's, &'static mut Inventory>,
    buy_orders: Query<'w, 's, &'static mut BuyOrders>,
    sell_orders: Query<'w, 's, &'static mut SellOrders>,
}

impl InventoryParams<'_, '_> {
    /// Applies the provided change to the inventories of both trading partners, as long as they still exist.
    fn modify_both(
        &mut self,
        ship: ShipEntity,
        task: &ExchangeWares,
        modification: impl Fn(&mut Inventory, TradeIntent, &ItemManifest),
    ) {
        let intent = task.exchange_data.intent();
        for (entity, intent) in [
            (Entity::from(ship), intent),
            (Entity::from(task.target), intent.inverted()),
        ] {
            let Ok(mut inventory) = self.inventories.get_mut(entity) else {
                continue;
            };

            modification(&mut inventory, intent, &self.item_manifest);

            if let Ok(mut buy_orders) = self.buy_orders.get_mut(entity) {
                buy_orders.update(&inventory, &self.item_manifest);
            }
            if let Ok(mut sell_orders) = self.sell_orders.get_mut(entity) {
                sell_orders.update(&inventory, &self.item_manifest);
            }
        }
    }

    fn cancel_orders(&mut self, ship: ShipEntity, task: &ExchangeWares) {
        let data = &task.exchange_data;
        self.modify_both(ship, task, |inventory, intent, item_manifest| {
            inventory.cancel_order(data.item_id(), intent, data.amount(), item_manifest)
        });
    }
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<ExchangeWares>,
            Option<&'static IsDocked>,
        ),
    >,
    inventories: Query<'w, 's, (), With<Inventory>>,
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    inventories: InventoryParams<'w, 's>,
    inventory_update_writer: MessageWriter<'w, InventoryUpdateForProductionMessage>,
}

impl TaskLifecycle for ExchangeWares {
    type CreationParams = InventoryParams<'static, 'static>;
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = InventoryParams<'static, 'static>;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        params: &mut InventoryParams,
    ) -> BevyResult {
        let mut task = command.task_data.clone();
        let item_id = task.exchange_data.item_id();
        let intent = task.exchange_data.intent();

        // Someone else might have been faster, so we need to verify that this trade is still possible.
        let amount = {
            let ship = params
                .inventories
                .get(command.entity)
                .map_err(|_| plan.error(TaskCreationErrorReason::OwnEntityNotFound))?;
            let target = params
                .inventories
                .get(task.target.into())
                .map_err(|_| plan.error(TaskCreationErrorReason::TargetNotFound))?;

            let (buyer, available_amount) = match intent {
                // We can't rely on whatever our trading partner is going to produce or purchase in the future.
                TradeIntent::Buy => (
                    ship,
                    target.get(&item_id).map_or(0, |x| x.available_right_now()),
                ),
                // Previous tasks within our own queue might have to pick these up first.
                TradeIntent::Sell => (target, ship.amount_available_for_sale(&item_id)),
            };

            task.exchange_data
                .amount()
                .min(available_amount)
                .min(buyer.remaining_space_for(&item_id, &params.item_manifest))
        };

        if amount == 0 {
            return Err(plan.error(TaskCreationErrorReason::NothingToExchange));
        }
        task.exchange_data = ExchangeWareData::new(intent, item_id, amount);

        plan.dock_at(task.target)?;

        // Nothing may fail beyond this point
        params.modify_both(
            command.entity.into(),
            &task,
            |inventory, intent, item_manifest| {
                inventory.create_order(item_id, intent, amount, item_manifest)
            },
        );
        plan.push(task);

        Ok(())
    }

    fn on_started(
        _ship: ShipEntity,
        task: &mut Self,
        simulation_time: &mut Res<SimulationTime>,
    ) -> BevyResult {
        task.finishes_at = simulation_time.now().add_seconds(2);
        Ok(())
    }

    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let now = params.simulation_time.now();
        let results = ParallelTaskResults::default();

        params.ships.par_iter().for_each(|(entity, task, docked)| {
            let target = Entity::from(task.target);
            let is_docked_at_target = docked.is_some_and(|x| Entity::from(x.at) == target);

            if !is_docked_at_target || !params.inventories.contains(target) {
                results.add(entity, TaskResult::Aborted);
            } else if now.has_passed(task.finishes_at) {
                results.add(entity, TaskResult::Finished);
            }
        });

        results.into_sorted()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut CompletionParams) -> BevyResult {
        let data = &task.exchange_data;
        let intent = data.intent();

        let is_possible = params
            .inventories
            .inventories
            .get_many([ship.into(), task.target.into()])
            .is_ok_and(|[this, other]| {
                this.can_complete_order(&data.item_id(), intent, data.amount())
                    && other.can_complete_order(&data.item_id(), intent.inverted(), data.amount())
            });

        if !is_possible {
            return Err("The items for this trade are not available".into());
        }

        params
            .inventories
            .modify_both(ship, task, |inventory, intent, item_manifest| {
                inventory.complete_order(data.item_id(), intent, data.amount(), item_manifest)
            });

        for entity in [ship.into(), task.target.into()] {
            params
                .inventory_update_writer
                .write(InventoryUpdateForProductionMessage::new(entity));
        }

        Ok(())
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        _state: CancelledTaskState,
        params: &mut InventoryParams,
    ) -> BevyResult {
        params.cancel_orders(ship, task);
        Ok(())
    }
}
