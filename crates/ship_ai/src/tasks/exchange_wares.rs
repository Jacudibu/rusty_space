use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Or, Query, Res, With};
use common::components::ship_task::ShipTask;
use common::components::{ClosedGate, ConstructionSite, Generator, IsDocked, Owner};
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::events::{GeneratorWasSuppliedEvent, InventoryForProductionChangedEvent};
use common::sector_ownership::SectorOwnership;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::{ShipEntity, TypedEntity};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::ExchangeWares;
use economy::ExchangeWareData;
use economy::TradeIntent;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{ItemId, ItemManifest};

/// These don't want anything that isn't part of their [BuyOrders].
type OnlyAcceptsDemand = Or<(With<ConstructionSite>, With<Generator>, With<ClosedGate>)>;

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
    pub(crate) fn possible_amount(&self, ship: ShipEntity, task: &ExchangeWares) -> u32 {
        let data = &task.exchange_data;
        let (intent, item_id) = (data.intent(), data.item_id());
        data.amount()
            .min(self.of_ship(ship, intent, item_id))
            .min(self.of_target(task.target, intent, item_id))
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
pub struct InventoryParams<'w, 's> {
    pub item_manifest: Res<'w, ItemManifest>,
    pub inventories: Query<'w, 's, &'static mut Inventory>,
    pub buy_orders: Query<'w, 's, &'static mut BuyOrders>,
    pub sell_orders: Query<'w, 's, &'static mut SellOrders>,
    demanding: Query<'w, 's, (), OnlyAcceptsDemand>,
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
    #[allow(clippy::type_complexity)]
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<ExchangeWares>,
            Option<&'static IsDocked>,
            Option<&'static Owner>,
        ),
    >,
    generators: Query<'w, 's, &'static Owner, With<Generator>>,
    closed_gates: Query<'w, 's, (), With<ClosedGate>>,
    ownership: SectorOwnership<'w, 's>,
    inventories: Query<'w, 's, (), With<Inventory>>,
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    inventories: InventoryParams<'w, 's>,
    inventory_update_writer: MessageWriter<'w, InventoryForProductionChangedEvent>,
    generators: Query<'w, 's, (), With<Generator>>,
    owners: Query<'w, 's, &'static Owner>,
    generator_supply_writer: MessageWriter<'w, GeneratorWasSuppliedEvent>,
}

impl TaskLifecycle for ExchangeWares {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = InventoryParams<'static, 'static>;

    fn check(
        &self,
        _ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find_docking_bay(self.target)
    }

    fn create_tasks(mut self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
        let params = &mut params.inventories;
        let item_id = self.exchange_data.item_id();
        let intent = self.exchange_data.intent();

        // Someone else might have been faster, so we need to verify that this trade is still possible.
        let amount = {
            let ship = params
                .inventories
                .get(plan.ship().into())
                .map_err(|_| plan.error(TaskCreationErrorReason::OwnEntityNotFound))?;
            let target = params
                .inventories
                .get(self.target.into())
                .map_err(|_| plan.error(TaskCreationErrorReason::TargetNotFound))?;

            let limit_of_ship = match intent {
                TradeIntent::Buy => ship.remaining_space_for(&item_id, &params.item_manifest),
                // Previous tasks within our own queue might have to pick these up first.
                TradeIntent::Sell => plan.amount_available_for_sale(ship, item_id),
            };
            let demand = params
                .buy_orders
                .get(self.target.into())
                .ok()
                .filter(|_| params.demanding.contains(self.target.into()));
            let limit_of_target =
                limit_of_target(target, demand, intent, item_id, &params.item_manifest);

            self.exchange_data
                .amount()
                .min(limit_of_ship)
                .min(limit_of_target)
        };

        if amount == 0 {
            return Err(plan.error(TaskCreationErrorReason::NothingToExchange));
        }
        self.exchange_data = ExchangeWareData::new(intent, item_id, amount);

        plan.dock_at(self.target)?;

        // Nothing may fail beyond this point
        params.modify_both(plan.ship(), &self, |inventory, intent, item_manifest| {
            inventory.create_order(item_id, intent, amount, item_manifest)
        });
        plan.push(self);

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

        params
            .ships
            .par_iter()
            .for_each(|(entity, task, docked, owner)| {
                let target = Entity::from(task.target);
                let is_docked_at_target = docked.is_some_and(|x| Entity::from(x.at) == target);

                // Someone else might have claimed the sector in the meantime, and there's no need to help them
                let belongs_to_someone_else = params
                    .generators
                    .get(target)
                    .is_ok_and(|x| owner.is_none_or(|owner| owner.faction_id != x.faction_id))
                    || (params.closed_gates.contains(target)
                        && owner.is_none_or(|owner| {
                            !params.ownership.may_open(owner.faction_id, target.into())
                        }));

                if !is_docked_at_target
                    || !params.inventories.contains(target)
                    || belongs_to_someone_else
                {
                    results.add(entity, TaskResult::Aborted);
                } else if now.has_passed(task.finishes_at) {
                    results.add(entity, TaskResult::Finished);
                }
            });

        results.into_vec()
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
                .write(InventoryForProductionChangedEvent::new(entity));
        }

        if intent == TradeIntent::Sell
            && params.generators.contains(task.target.into())
            && let Ok(owner) = params.owners.get(ship.into())
        {
            params
                .generator_supply_writer
                .write(GeneratorWasSuppliedEvent {
                    generator: Entity::from(task.target).into(),
                    faction: owner.faction_id,
                });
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

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::ecs::message::Messages;
    use bevy::prelude::App;
    use common::commands::TaskInsertionMode;
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::types::entity_wrappers::TypedEntity;
    use economy::ExchangeWareData::{Buy, Sell};
    use game_data::IRON_ORE_ITEM_ID as IRON;
    use rstest::rstest;

    const TICKS_PER_TRADE: usize = 20;

    fn trade(station: Entity, data: ExchangeWareData) -> ExchangeWares {
        ExchangeWares::new(TypedEntity::Station(station.into()), data)
    }

    /// Both the ship and the station have some iron, and enough storage space for 100.
    fn create_app(iron_of_ship: u32, iron_of_station: u32) -> (App, Entity, Entity) {
        let (mut app, station, [ship]) = create_app_with_station();
        for (entity, amount) in [(ship, iron_of_ship), (station, iron_of_station)] {
            set_storage_space(&mut app, entity, IRON, 100);
            give(&mut app, entity, IRON, amount);
        }
        (app, station, ship)
    }

    fn planned_trades(app: &App, ship: Entity) -> Vec<ExchangeWareData> {
        get::<TaskQueue>(app, ship)
            .kinds()
            .filter_map(|x| match x {
                TaskKind::ExchangeWares { data } => Some(data.exchange_data),
                _ => None,
            })
            .collect()
    }

    #[rstest]
    #[case::everything_is_available(Buy(IRON, 20), 10, 50, 20)]
    #[case::station_does_not_have_enough(Buy(IRON, 20), 10, 5, 5)]
    #[case::ship_does_not_have_enough_space(Buy(IRON, 20), 90, 50, 10)]
    #[case::everything_is_available(Sell(IRON, 20), 50, 10, 20)]
    #[case::ship_does_not_have_enough(Sell(IRON, 20), 5, 10, 5)]
    #[case::station_does_not_have_enough_space(Sell(IRON, 20), 50, 90, 10)]
    fn creation_reserves_what_is_possible(
        #[case] data: ExchangeWareData,
        #[case] iron_of_ship: u32,
        #[case] iron_of_station: u32,
        #[case] expected: u32,
    ) {
        let (mut app, station, ship) = create_app(iron_of_ship, iron_of_station);

        assert_eq!(
            vec![
                "MoveToEntity",
                "RequestAccess",
                "DockAtEntity",
                "ExchangeWares"
            ],
            plan(&mut app, ship, trade(station, data))
        );

        let task = get::<TaskQueue>(&app, ship).kinds().last();
        assert!(matches!(
            task,
            Some(TaskKind::ExchangeWares { data }) if data.exchange_data.amount() == expected
        ));

        let (buyer, seller) = match data.intent() {
            TradeIntent::Buy => (ship, station),
            TradeIntent::Sell => (station, ship),
        };
        let planned = |entity| get::<Inventory>(&app, entity).get(&IRON).unwrap();
        assert_eq!(expected, planned(buyer).planned_incoming);
        assert_eq!(0, planned(buyer).planned_selling);
        assert_eq!(expected, planned(seller).planned_selling);
        assert_eq!(0, planned(seller).planned_incoming);
        assert_eq!(iron_of_ship, stored(&app, ship, IRON));
        assert_eq!(iron_of_station, stored(&app, station, IRON));
    }

    #[rstest]
    #[case::nothing_to_buy(Buy(IRON, 20), 10, 0)]
    #[case::ship_is_full(Buy(IRON, 20), 100, 50)]
    #[case::nothing_to_sell(Sell(IRON, 20), 0, 10)]
    #[case::station_is_full(Sell(IRON, 20), 50, 100)]
    fn creation_fails_if_nothing_can_be_exchanged(
        #[case] data: ExchangeWareData,
        #[case] iron_of_ship: u32,
        #[case] iron_of_station: u32,
    ) {
        let (mut app, station, ship) = create_app(iron_of_ship, iron_of_station);

        assert!(plan(&mut app, ship, trade(station, data)).is_empty());
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[test]
    fn creation_takes_previous_trades_into_account() {
        let (mut app, station, ship) = create_app(0, 30);

        plan(&mut app, ship, trade(station, Buy(IRON, 20)));
        plan(&mut app, ship, trade(station, Buy(IRON, 20)));

        assert_eq!(
            vec![Buy(IRON, 20), Buy(IRON, 10)],
            planned_trades(&app, ship)
        );
    }

    #[rstest]
    #[case::goods_are_bought_later(0, vec![Buy(IRON, 20)], 0)]
    #[case::some_goods_are_already_on_board(5, vec![Buy(IRON, 20)], 5)]
    #[case::goods_are_needed_later(15, vec![Sell(IRON, 10)], 5)]
    #[case::goods_are_needed_before_there_are_new_ones(15, vec![Sell(IRON, 10), Buy(IRON, 20)], 5)]
    #[case::goods_are_replaced_in_time(5, vec![Buy(IRON, 20), Sell(IRON, 20)], 5)]
    #[case::not_enough_goods_are_replaced_in_time(5, vec![Buy(IRON, 20), Sell(IRON, 25)], 0)]
    fn prepended_sales_do_not_interfere_with_later_trades(
        #[case] iron_of_ship: u32,
        #[case] later_trades: Vec<ExchangeWareData>,
        #[case] expected: u32,
        #[values(true, false)] is_cancelled: bool,
    ) {
        let (mut app, station, ship) = create_app(iron_of_ship, 50);
        for data in &later_trades {
            plan(&mut app, ship, trade(station, *data));
        }
        assert_eq!(later_trades, planned_trades(&app, ship));

        let sale = trade(station, Sell(IRON, 100));
        command(&mut app, ship, sale, TaskInsertionMode::Prepend);
        app.update();

        let mut expected_trades = later_trades;
        if expected > 0 {
            expected_trades.insert(0, Sell(IRON, expected));
        }
        assert_eq!(expected_trades, planned_trades(&app, ship));

        if is_cancelled {
            cancel(&mut app, ship);
            assert_eq!(iron_of_ship, stored(&app, ship, IRON));
        } else {
            run_until(&mut app, 1000, "all trades to be completed", |app| {
                is_idle(app, ship)
            });
            let iron = expected_trades
                .iter()
                .fold(iron_of_ship, |iron, trade| match trade {
                    Buy(_, amount) => iron + amount,
                    Sell(_, amount) => iron - amount,
                });
            assert_eq!(iron, stored(&app, ship, IRON));
        }
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[rstest]
    #[case(Buy(IRON, 20), 30, 30)]
    #[case(Sell(IRON, 20), 0, 60)]
    #[case(Sell(IRON, 5), 5, 45)]
    fn goods_are_exchanged_after_two_seconds(
        #[case] data: ExchangeWareData,
        #[case] expected_for_ship: u32,
        #[case] expected_for_station: u32,
    ) {
        let (iron_of_ship, iron_of_station) = match data {
            Buy(..) => (10, 50),
            Sell(_, amount) => (expected_for_ship + amount, expected_for_station - amount),
        };
        let (mut app, station, ship) = create_app(iron_of_ship, iron_of_station);
        dock(&mut app, ship, station);

        assert_eq!(
            vec!["ExchangeWares"],
            plan(&mut app, ship, trade(station, data))
        );
        run_ticks(&mut app, TICKS_PER_TRADE - 1);
        assert!(is_executing::<ExchangeWares>(&app, ship));
        assert_eq!(iron_of_ship, stored(&app, ship, IRON));
        assert_eq!(iron_of_station, stored(&app, station, IRON));

        app.update();
        assert!(is_idle(&app, ship));
        assert_eq!(expected_for_ship, stored(&app, ship, IRON));
        assert_eq!(expected_for_station, stored(&app, station, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[test]
    fn production_is_notified_about_the_new_goods() {
        let (mut app, station, ship) = create_app(20, 0);
        dock(&mut app, ship, station);
        plan(&mut app, ship, trade(station, Sell(IRON, 20)));

        let notified = |app: &App| -> Vec<Entity> {
            let messages = app
                .world()
                .resource::<Messages<InventoryForProductionChangedEvent>>();
            messages
                .get_cursor()
                .read(messages)
                .map(|x| x.entity)
                .collect()
        };
        assert!(notified(&app).is_empty());

        run_ticks(&mut app, TICKS_PER_TRADE);
        assert_eq!(vec![ship, station], notified(&app));
    }

    #[test]
    fn can_not_be_cancelled_while_active() {
        let (mut app, station, ship) = create_app(0, 50);
        dock(&mut app, ship, station);
        plan(&mut app, ship, trade(station, Buy(IRON, 20)));

        cancel(&mut app, ship);
        assert!(is_executing::<ExchangeWares>(&app, ship));
        assert_eq!(40, total_planned(&mut app, IRON));
    }

    #[rstest]
    #[case(Buy(IRON, 20))]
    #[case(Sell(IRON, 20))]
    fn cancelling_releases_everything_that_was_reserved(
        #[case] data: ExchangeWareData,
        #[values(true, false)] is_active: bool,
    ) {
        let (mut app, station, ship) = create_app(50, 50);
        if is_active {
            dock(&mut app, ship, station);
        }
        plan(&mut app, ship, trade(station, data));
        assert_eq!(is_active, is_executing::<ExchangeWares>(&app, ship));

        if is_active {
            abort(&mut app, ship);
        } else {
            cancel_queue(&mut app, ship);
        }

        assert_eq!(0, total_planned(&mut app, IRON));
        for entity in [ship, station] {
            assert_eq!(50, stored(&app, entity, IRON));
            assert_eq!(
                50,
                get::<Inventory>(&app, entity).amount_available_for_sale(&IRON)
            );
        }
    }

    #[test]
    fn aborts_if_the_station_is_destroyed() {
        let (mut app, station, ship) = create_app(0, 50);
        dock(&mut app, ship, station);
        plan(&mut app, ship, trade(station, Buy(IRON, 20)));

        app.world_mut().entity_mut(station).despawn();
        run_ticks(&mut app, TICKS_PER_TRADE + 1);

        assert!(is_idle(&app, ship));
        assert_eq!(0, total_stored(&mut app, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[test]
    fn aborts_if_the_ship_is_not_docked() {
        let (mut app, station, ship) = create_app(0, 50);
        execute(
            &mut app,
            ship,
            [trade(station, Buy(IRON, 20)).into(), wait(ship)],
        );
        app.update();

        assert!(is_idle(&app, ship));
        assert_eq!(0, stored(&app, ship, IRON));
    }

    #[test]
    fn nothing_is_exchanged_if_the_goods_have_disappeared() {
        let (mut app, station, ship) = create_app(0, 50);
        dock(&mut app, ship, station);
        plan(&mut app, ship, trade(station, Buy(IRON, 20)));

        set_storage_space(&mut app, station, IRON, 100);
        run_ticks(&mut app, TICKS_PER_TRADE + 1);

        assert!(is_idle(&app, ship));
        assert_eq!(0, total_stored(&mut app, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }
}
