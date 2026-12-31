use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::cargo_hatch::CargoHatch;
use crate::utility::item_exchange::InventoryParams;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::ship_task::ShipTask;
use common::constants::BevyResult;
use common::events::CargoWasDroppedEvent;
use common::events::task_events::CancelledTaskState;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::DropCargo;
use economy::TradeIntent;

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    inventories: InventoryParams<'w, 's>,
    hatch: CargoHatch<'w, 's>,
    drop_writer: MessageWriter<'w, CargoWasDroppedEvent>,
}

impl TaskLifecycle for DropCargo {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = (
        Res<'static, SimulationTime>,
        Query<'static, 'static, (Entity, &'static ShipTask<DropCargo>)>,
    );
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = InventoryParams<'static, 'static>;

    fn check(
        &self,
        _ship: ShipEntity,
        _requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        Ok(self.position)
    }

    fn create_tasks(mut self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
        let inventories = &mut params.inventories;
        let available = inventories.amount_available_for_sale(plan, self.item_id)?;
        self.amount = self.amount.min(available);
        if self.amount == 0 {
            return Err(plan.error(TaskCreationErrorReason::NothingToExchange));
        }
        plan.move_to_position(self.position)?;

        // Nothing may fail beyond this point
        inventories.modify(plan.ship().into(), |inventory, item_manifest| {
            inventory.create_order(self.item_id, TradeIntent::Sell, self.amount, item_manifest)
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

    /// The player might have dragged the waypoint somewhere else since then, so it doesn't matter where the ship is by now.
    fn update(
        (simulation_time, ships): (Res<SimulationTime>, Query<(Entity, &ShipTask<DropCargo>)>),
    ) -> Vec<(ShipEntity, TaskResult)> {
        let now = simulation_time.now();
        ships
            .iter()
            .filter(|(_, task)| now.has_passed(task.finishes_at))
            .map(|(ship, _)| (ship.into(), TaskResult::Finished))
            .collect()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut CompletionParams) -> BevyResult {
        let inventories = &mut params.inventories;
        let (item, amount) = (task.item_id, task.amount);

        let inventory = inventories.inventories.get(ship.into())?;
        if !inventory.can_complete_order(&item, TradeIntent::Sell, amount) {
            return Err("The cargo is not on board".into());
        }

        inventories.modify(ship.into(), |inventory, item_manifest| {
            inventory.complete_order(item, TradeIntent::Sell, amount, item_manifest)
        });
        if let Some(position) = params.hatch.position_behind(ship) {
            params.drop_writer.write(CargoWasDroppedEvent {
                position,
                items: vec![(item, amount)],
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
        params.modify(ship.into(), |inventory, item_manifest| {
            inventory.cancel_order(task.item_id, TradeIntent::Sell, task.amount, item_manifest)
        });
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use crate::{ChangeWaypointCommand, WaypointChange};
    use bevy::prelude::{App, Vec2, With};
    use common::components::CargoCrate;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use economy::{Inventory, TradeOrder};
    use game_data::IRON_ORE_ITEM_ID as IRON;
    use game_data::{ItemId, SILICA_ITEM_ID as SILICA};
    use rstest::rstest;

    struct Universe {
        app: App,
        ship: Entity,
        sector: Entity,
    }

    impl Universe {
        fn new(iron: u32) -> Self {
            let mut universe = create_test_app();
            universe.sectors.add(LEFT_SECTOR);
            add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
            let mut app = universe.build();
            let [ship] = find_ships(&mut app);
            set_storage_space(&mut app, ship, IRON, 100);
            give(&mut app, ship, IRON, iron);
            let sector = find_sector(&mut app, LEFT_SECTOR);
            Self { app, ship, sector }
        }

        fn at(&self, x: f32) -> SectorPosition {
            SectorPosition::new(self.sector.into(), Vec2::new(x, 0.0))
        }

        fn drop(&mut self, item: ItemId, amount: u32, x: f32) -> Vec<&'static str> {
            let task = DropCargo::new(self.at(x), item, amount);
            plan(&mut self.app, self.ship, task)
        }

        fn wait(&mut self) {
            let ship = self.ship;
            run_until(&mut self.app, 1000, "the ship to be done", |app| {
                is_idle(app, ship)
            });
        }

        fn crates(&mut self) -> usize {
            count::<With<CargoCrate>>(&mut self.app)
        }
    }

    #[rstest]
    #[case::some(8, 8)]
    #[case::everything(20, 20)]
    #[case::more_than_there_is(30, 20)]
    fn cargo_ends_up_in_a_crate(#[case] amount: u32, #[case] expected: u32) {
        let mut universe = Universe::new(20);
        assert_eq!(
            vec!["MoveToPosition", "DropCargo"],
            universe.drop(IRON, amount, 100.0)
        );
        assert_eq!(expected, total_planned(&mut universe.app, IRON));
        assert_eq!(0, universe.crates());

        universe.wait();
        assert_eq!(0, total_planned(&mut universe.app, IRON));
        assert_eq!(20 - expected, stored(&universe.app, universe.ship, IRON));
        let cargo_crate = single::<CargoCrate>(&mut universe.app);
        assert_eq!(expected, stored(&universe.app, cargo_crate, IRON));
        let target = universe.at(100.0);
        assert!(distance(&universe.app, cargo_crate, target) < 40.0);
    }

    #[test]
    fn there_has_to_be_something_on_board() {
        let mut universe = Universe::new(20);
        assert!(universe.drop(SILICA, 5, 100.0).is_empty());
        assert!(universe.drop(IRON, 0, 100.0).is_empty());

        universe.drop(IRON, 15, 100.0);
        universe.drop(IRON, 15, 0.0);
        // There were only five left
        assert_eq!(20, total_planned(&mut universe.app, IRON));
        assert_eq!(4, planned_tasks(&universe.app, universe.ship).len());
        assert_eq!(4, universe.drop(IRON, 15, 0.0).len());
    }

    #[rstest]
    fn cancelling_keeps_the_cargo_on_board(#[values(true, false)] is_active: bool) {
        let mut universe = Universe::new(20);
        let ship = universe.ship;
        universe.drop(IRON, 20, 100.0);
        if is_active {
            run_until(&mut universe.app, 1000, "the ship to arrive", |app| {
                is_executing::<DropCargo>(app, ship)
            });
            abort(&mut universe.app, ship);
        } else {
            cancel_queue(&mut universe.app, ship);
        }
        run_ticks(&mut universe.app, 30);

        let inventory = get::<Inventory>(&universe.app, ship);
        assert_eq!(20, inventory.amount_available_for_sale(&IRON));
        assert_eq!(0, total_planned(&mut universe.app, IRON));
        assert_eq!(0, universe.crates());
    }

    /// There's a waypoint, so players are able to drag it somewhere else.
    #[test]
    fn the_destination_can_be_changed() {
        let mut universe = Universe::new(20);
        universe.drop(IRON, 20, 100.0);
        let target = universe.at(-100.0);
        let task = task_id(&universe.app, universe.ship, 0).unwrap();
        universe
            .app
            .world_mut()
            .write_message(ChangeWaypointCommand {
                entity: universe.ship.into(),
                task,
                change: WaypointChange::MoveTo(target),
            });
        universe.app.update();

        universe.wait();
        let cargo_crate = single::<CargoCrate>(&mut universe.app);
        assert!(distance(&universe.app, cargo_crate, target) < 40.0);
    }

    #[test]
    fn everything_inside_a_crate_is_for_free() {
        let mut universe = Universe::new(20);
        universe.drop(IRON, 20, 100.0);
        universe.wait();
        let cargo_crate = single::<CargoCrate>(&mut universe.app);
        let order = &get::<economy::SellOrders>(&universe.app, cargo_crate).orders()[&IRON];
        assert_eq!((20, 0), (order.amount, order.price));
    }
}
