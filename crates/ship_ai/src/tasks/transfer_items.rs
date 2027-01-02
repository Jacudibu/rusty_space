use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::item_exchange::InventoryParams;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res, With};
use common::components::ship_task::ShipTask;
use common::components::{ClosedGate, Generator, Owner};
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::events::{GeneratorWasSuppliedEvent, InventoryForProductionChangedEvent};
use common::sector_ownership::SectorOwnership;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::TransferItems;
use economy::{Inventory, TradeIntent};
use game_data::ENERGY_CELL_ITEM_ID;

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<TransferItems>,
            &'static SectorPosition,
            Option<&'static Owner>,
        ),
    >,
    targets: Query<'w, 's, &'static SectorPosition, With<Inventory>>,
    generators: Query<'w, 's, &'static Owner, With<Generator>>,
    closed_gates: Query<'w, 's, (), With<ClosedGate>>,
    ownership: SectorOwnership<'w, 's>,
}

impl UpdateParams<'_, '_> {
    /// Someone else might have claimed the sector in the meantime, and there's no need to help them.
    fn belongs_to_someone_else(&self, target: Entity, owner: Option<&Owner>) -> bool {
        if let Ok(owner_of_generator) = self.generators.get(target) {
            return owner.is_none_or(|x| x.faction_id != owner_of_generator.faction_id);
        }
        self.closed_gates.contains(target)
            && owner.is_none_or(|x| !self.ownership.may_open(x.faction_id, target.into()))
    }
}

#[derive(SystemParam)]
pub struct CompletionParams<'w, 's> {
    inventories: InventoryParams<'w, 's>,
    inventory_update_writer: MessageWriter<'w, InventoryForProductionChangedEvent>,
    generators: Query<'w, 's, (), With<Generator>>,
    owners: Query<'w, 's, &'static Owner>,
    generator_supply_writer: MessageWriter<'w, GeneratorWasSuppliedEvent>,
}

impl TaskLifecycle for TransferItems {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = CompletionParams<'static, 'static>;
    type CancellationParams = InventoryParams<'static, 'static>;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find_transfer_partner(ship, self.target)
    }

    fn create_tasks(mut self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
        let inventories = &mut params.inventories;
        self.exchange_data = inventories.limit_exchange(plan, self.target, &self.exchange_data)?;
        plan.move_to_entity(self.target)?;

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

        params
            .ships
            .par_iter()
            .for_each(|(entity, task, position, owner)| {
                let target = Entity::from(task.target);
                let Ok(target_position) = params.targets.get(target) else {
                    results.add(entity, TaskResult::Aborted);
                    return;
                };

                if params.belongs_to_someone_else(target, owner) {
                    results.add(entity, TaskResult::Aborted);
                } else if !is_in_range(position, target_position) {
                    // Other ships don't wait for us, so we have to go after them
                    results.add(entity, TaskResult::NeedsNewPlan);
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

        // Goods for its upgrades don't wake it up
        if task.exchange_data.intent() == TradeIntent::Sell
            && task.exchange_data.item_id() == ENERGY_CELL_ITEM_ID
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
        params.cancel_orders(ship, task.target, &task.exchange_data);
        Ok(())
    }
}

fn is_in_range(ship: &SectorPosition, target: &SectorPosition) -> bool {
    let distance_squared = (ship.local_position).distance_squared(target.local_position);
    ship.sector == target.sector
        && distance_squared <= constants::ITEM_TRANSFER_RANGE * constants::ITEM_TRANSFER_RANGE
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::components::{InSector, Ship};
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::MoveToPosition;
    use economy::ExchangeWareData::{self, Buy, Sell};
    use game_data::{ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID as IRON};
    use rstest::rstest;

    const TICKS_PER_TRANSFER: usize = 20;

    /// "Ship 0" does all the work, "Ship 1" is right next to it.
    /// Both of them have some iron, and enough storage space for 100.
    fn create_app(iron_of_ship: u32, iron_of_target: u32) -> (App, Entity, Entity) {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add(left(200.0, 0.0), right(-200.0, 0.0));
        universe
            .stations
            .add(left(0.0, 200.0), "Station", PersistentFactionId::next())
            .with_basic_modules();
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 2);

        let mut app = universe.build();
        let [ship, target] = find_ships(&mut app);
        for (entity, amount) in [(ship, iron_of_ship), (target, iron_of_target)] {
            set_storage_space(&mut app, entity, IRON, 100);
            give(&mut app, entity, IRON, amount);
        }
        (app, ship, target)
    }

    fn transfer(target: Entity, data: ExchangeWareData) -> TransferItems {
        TransferItems::new(TypedEntity::Ship(target.into()), data)
    }

    /// Skips the way there, since they are already close enough.
    fn start_transfer(app: &mut App, ship: Entity, target: Entity, data: ExchangeWareData) {
        plan(app, ship, transfer(target, data));
        run_until(app, 100, "the transfer to start", |app| {
            is_executing::<TransferItems>(app, ship)
        });
    }

    #[rstest]
    #[case::everything_is_available(Buy(IRON, 20), 10, 50, 20)]
    #[case::target_does_not_have_enough(Buy(IRON, 20), 10, 5, 5)]
    #[case::ship_does_not_have_enough_space(Buy(IRON, 20), 90, 50, 10)]
    #[case::everything_is_available(Sell(IRON, 20), 50, 10, 20)]
    #[case::ship_does_not_have_enough(Sell(IRON, 20), 5, 10, 5)]
    #[case::target_does_not_have_enough_space(Sell(IRON, 20), 50, 90, 10)]
    fn creation_reserves_what_is_possible(
        #[case] data: ExchangeWareData,
        #[case] iron_of_ship: u32,
        #[case] iron_of_target: u32,
        #[case] expected: u32,
    ) {
        let (mut app, ship, target) = create_app(iron_of_ship, iron_of_target);
        // Nobody has to dock for this
        assert_eq!(
            vec!["MoveToEntity", "TransferItems"],
            plan(&mut app, ship, transfer(target, data))
        );

        let task = get::<TaskQueue>(&app, ship).kinds().last();
        assert!(matches!(
            task,
            Some(TaskKind::TransferItems { data }) if data.exchange_data.amount() == expected
        ));
        let (buyer, seller) = match data.intent() {
            TradeIntent::Buy => (ship, target),
            TradeIntent::Sell => (target, ship),
        };
        let planned = |entity| get::<Inventory>(&app, entity).get(&IRON).unwrap();
        assert_eq!(expected, planned(buyer).planned_incoming);
        assert_eq!(0, planned(buyer).planned_selling);
        assert_eq!(expected, planned(seller).planned_selling);
        assert_eq!(0, planned(seller).planned_incoming);
        assert_eq!(iron_of_ship, stored(&app, ship, IRON));
        assert_eq!(iron_of_target, stored(&app, target, IRON));
    }

    #[rstest]
    #[case::nothing_to_load(Buy(IRON, 20), 10, 0)]
    #[case::ship_is_full(Buy(IRON, 20), 100, 50)]
    #[case::nothing_to_unload(Sell(IRON, 20), 0, 10)]
    #[case::target_is_full(Sell(IRON, 20), 50, 100)]
    #[case::nothing_requested(Sell(IRON, 0), 50, 0)]
    fn creation_fails_if_nothing_can_be_transferred(
        #[case] data: ExchangeWareData,
        #[case] iron_of_ship: u32,
        #[case] iron_of_target: u32,
    ) {
        let (mut app, ship, target) = create_app(iron_of_ship, iron_of_target);
        assert!(plan(&mut app, ship, transfer(target, data)).is_empty());
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    /// Stations need a docking bay for that, and there's no point in moving things from one hand to the other.
    #[test]
    fn creation_fails_without_a_suitable_target() {
        let (mut app, ship, target) = create_app(50, 50);
        let station = find_by_name(&mut app, "Station");
        for target in [
            TypedEntity::Station(station.into()),
            TypedEntity::Ship(ship.into()),
            TypedEntity::Sector(find_sector(&mut app, LEFT_SECTOR).into()),
        ] {
            let task = TransferItems::new(target, Sell(IRON, 20));
            assert!(plan(&mut app, ship, task).is_empty(), "{target:?}");
        }

        app.world_mut().entity_mut(target).despawn();
        assert!(plan(&mut app, ship, transfer(target, Sell(IRON, 20))).is_empty());
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[rstest]
    #[case(Buy(IRON, 20), 30, 30)]
    #[case(Sell(IRON, 5), 5, 55)]
    fn items_are_transferred_after_two_seconds(
        #[case] data: ExchangeWareData,
        #[case] expected_for_ship: u32,
        #[case] expected_for_target: u32,
    ) {
        let (mut app, ship, target) = create_app(10, 50);
        start_transfer(&mut app, ship, target, data);

        run_while_executing::<TransferItems>(&mut app, ship, |app| {
            assert_eq!(10, stored(app, ship, IRON));
            assert_eq!(50, stored(app, target, IRON));
        });
        assert!(is_idle(&app, ship));
        assert_eq!(expected_for_ship, stored(&app, ship, IRON));
        assert_eq!(expected_for_target, stored(&app, target, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[test]
    fn takes_two_seconds() {
        let (mut app, ship, target) = create_app(50, 0);
        start_transfer(&mut app, ship, target, Sell(IRON, 20));
        run_ticks(&mut app, TICKS_PER_TRANSFER - 1);
        assert!(is_executing::<TransferItems>(&app, ship));
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, ship));
    }

    #[test]
    fn can_not_be_cancelled_while_active() {
        let (mut app, ship, target) = create_app(0, 50);
        start_transfer(&mut app, ship, target, Buy(IRON, 20));
        cancel(&mut app, ship);
        assert!(is_executing::<TransferItems>(&app, ship));
        assert_eq!(40, total_planned(&mut app, IRON));
    }

    #[rstest]
    #[case(Buy(IRON, 20))]
    #[case(Sell(IRON, 20))]
    fn cancelling_releases_everything_that_was_reserved(
        #[case] data: ExchangeWareData,
        #[values(true, false)] is_active: bool,
    ) {
        let (mut app, ship, target) = create_app(50, 50);
        if is_active {
            start_transfer(&mut app, ship, target, data);
            abort(&mut app, ship);
        } else {
            // It would already be there otherwise
            let far_away = Vec2::new(-200.0, 0.0);
            app.world_mut()
                .get_mut::<SectorPosition>(target)
                .unwrap()
                .local_position = far_away;
            plan(&mut app, ship, transfer(target, data));
            assert!(!is_executing::<TransferItems>(&app, ship));
            cancel_queue(&mut app, ship);
        }

        assert_eq!(0, total_planned(&mut app, IRON));
        for entity in [ship, target] {
            assert_eq!(50, stored(&app, entity, IRON));
            let inventory = get::<Inventory>(&app, entity);
            assert_eq!(50, inventory.amount_available_for_sale(&IRON));
        }
    }

    /// One of these only works because of the other one, and it doesn't matter which one of them is reverted first.
    #[test]
    fn trades_which_depend_on_each_other_can_be_aborted_together() {
        let (mut app, ship, target) = create_app(0, 50);
        plan(&mut app, ship, transfer(target, Buy(IRON, 20)));
        plan(&mut app, ship, transfer(target, Sell(IRON, 20)));
        assert_eq!(80, total_planned(&mut app, IRON));

        abort(&mut app, ship);
        assert_eq!(0, total_planned(&mut app, IRON));
        for (entity, expected) in [(ship, 0), (target, 50)] {
            let inventory = get::<Inventory>(&app, entity);
            assert_eq!(expected, inventory.amount_available_for_sale(&IRON));
        }
    }

    #[test]
    fn aborts_if_the_target_is_destroyed() {
        let (mut app, ship, target) = create_app(0, 50);
        start_transfer(&mut app, ship, target, Buy(IRON, 20));

        app.world_mut().entity_mut(target).despawn();
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, ship));
        assert_eq!(0, total_stored(&mut app, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    #[test]
    fn nothing_is_transferred_if_the_items_have_disappeared() {
        let (mut app, ship, target) = create_app(0, 50);
        start_transfer(&mut app, ship, target, Buy(IRON, 20));

        set_storage_space(&mut app, target, IRON, 100);
        run_ticks(&mut app, TICKS_PER_TRANSFER + 1);
        assert!(is_idle(&app, ship));
        assert_eq!(0, total_stored(&mut app, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    /// Other ships have better things to do than to wait for us.
    #[rstest]
    #[case::within_the_sector(LEFT_SECTOR, &["MoveToEntity", "TransferItems", "MoveToPosition"])]
    #[case::to_another_sector(
        RIGHT_SECTOR,
        &["MoveToEntity", "UseGate", "MoveToEntity", "TransferItems", "MoveToPosition"]
    )]
    fn ships_go_after_targets_which_move_away(
        #[case] sector: hexx::Hex,
        #[case] expected: &[&str],
        #[values(Buy(IRON, 20), Sell(IRON, 20))] data: ExchangeWareData,
    ) {
        let (mut app, ship, target) = create_app(50, 50);
        start_transfer(&mut app, ship, target, data);
        let left_sector = find_sector(&mut app, LEFT_SECTOR);
        let next: MoveToPosition = move_to(left_sector, Vec2::ZERO);
        command(&mut app, ship, next, TaskInsertionMode::Append);
        app.update();

        // It's a lot faster than usual
        let destination = find_sector(&mut app, sector);
        app.world_mut().entity_mut(target).insert((
            SectorPosition::new(destination.into(), Vec2::new(-150.0, 0.0)),
            InSector::<Ship>::new(destination.into()),
        ));
        run_ticks(&mut app, 2);
        assert_eq!(expected, planned_tasks(&app, ship));
        // Nobody else is able to take it in the meantime
        assert_eq!(40, total_planned(&mut app, IRON));

        run_until(&mut app, 2000, "everything to be done", |app| {
            is_idle(app, ship)
        });
        let (for_ship, for_target) = match data {
            Buy(..) => (70, 30),
            Sell(..) => (30, 70),
        };
        assert_eq!(for_ship, stored(&app, ship, IRON));
        assert_eq!(for_target, stored(&app, target, IRON));
        assert_eq!(0, total_planned(&mut app, IRON));
    }

    /// Supplying it would only help whoever was faster.
    #[test]
    fn aborts_if_someone_else_claims_the_generator() {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
        let mut app = universe.build();
        let [ship] = find_ships(&mut app);
        give(&mut app, ship, ENERGY_CELL_ITEM_ID, 5);
        let generator = single::<Generator>(&mut app);

        let target = TypedEntity::Generator(generator.into());
        let task = TransferItems::new(target, Sell(ENERGY_CELL_ITEM_ID, 5));
        plan(&mut app, ship, task);
        run_until(&mut app, 1000, "the transfer to start", |app| {
            is_executing::<TransferItems>(app, ship)
        });
        app.world_mut().entity_mut(generator).insert(Owner {
            faction_id: PersistentFactionId::next(),
        });
        app.update();
        assert!(!is_executing::<TransferItems>(&app, ship));
        assert_eq!(5, stored(&app, ship, ENERGY_CELL_ITEM_ID));
        assert_eq!(0, total_planned(&mut app, ENERGY_CELL_ITEM_ID));
    }
}
