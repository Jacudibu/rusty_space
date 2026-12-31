use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::docking_places::DockingPlaces;
use crate::utility::item_exchange::InventoryParams;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res, With};
use common::components::IsDocked;
use common::components::ship_task::ShipTask;
use common::constants::BevyResult;
use common::events::InventoryForProductionChangedEvent;
use common::events::task_events::CancelledTaskState;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::ExchangeWares;
use economy::Inventory;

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
    docking_places: DockingPlaces<'w, 's>,
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    inventories: InventoryParams<'w, 's>,
    inventory_update_writer: MessageWriter<'w, InventoryForProductionChangedEvent>,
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
        let dock = requirements.docking_places.for_exchange_with(self.target);
        requirements.find_docking_bay(dock.ok_or(TaskCreationErrorReason::TargetHasNoDockingBay)?)
    }

    fn create_tasks(mut self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
        let inventories = &mut params.inventories;
        self.exchange_data = inventories.limit_exchange(plan, self.target, &self.exchange_data)?;
        let docking_places = &params.requirements.docking_places;
        let dock = docking_places.for_exchange_with(self.target);
        plan.dock_at(
            dock.ok_or_else(|| plan.error(TaskCreationErrorReason::TargetHasNoDockingBay))?,
        )?;

        // Nothing may fail beyond this point
        inventories.create_orders(plan.ship(), self.target, &self.exchange_data);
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

        params.ships.par_iter().for_each(|(entity, task, docked)| {
            let target = Entity::from(task.target);
            let dock = params.docking_places.for_exchange_with(task.target);
            let is_docked_at_target = docked
                .zip(dock)
                .is_some_and(|(docked, dock)| Entity::from(docked.at) == Entity::from(dock));

            if !is_docked_at_target || !params.inventories.contains(target) {
                results.add(entity, TaskResult::Aborted);
            } else if now.has_passed(task.finishes_at) {
                results.add(entity, TaskResult::Finished);
            }
        });

        results.into_vec()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut CompletionParams) -> BevyResult {
        params
            .inventories
            .complete_orders(ship, task.target, &task.exchange_data)?;

        for entity in [ship.into(), task.target.into()] {
            params
                .inventory_update_writer
                .write(InventoryForProductionChangedEvent::new(entity));
        }
        Ok(())
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        _state: CancelledTaskState,
        params: &mut InventoryParams,
    ) -> BevyResult {
        params.cancel_orders(ship, task.target, &task.exchange_data);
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
    use economy::ExchangeWareData::{self, Buy, Sell};
    use economy::TradeIntent;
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
