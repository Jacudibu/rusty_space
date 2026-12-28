use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_next_to;
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::commands::SendSignalCommand;
use common::components::GasHarvester;
use common::components::interaction_queue::InteractionQueue;
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::{HarvestGas, RequestAccess, RequestAccessGoal};
use economy::Inventory;
use game_data::ItemManifest;

const MILLISECONDS_BETWEEN_UPDATES: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

fn harvest(
    task: &mut HarvestGas,
    inventory: &mut Inventory,
    now: CurrentSimulationTimestamp,
    harvester: &GasHarvester,
    item_manifest: &ItemManifest,
) -> TaskResult {
    let Some(next_update) = &mut task.next_update else {
        return TaskResult::Ongoing;
    };
    if now.has_not_passed(*next_update) {
        return TaskResult::Ongoing;
    }
    next_update.add_milliseconds(MILLISECONDS_BETWEEN_UPDATES);

    let remaining_space = inventory.remaining_space_for(&task.gas, item_manifest);
    let harvested_amount = harvester.amount_per_second.min(remaining_space);
    inventory.add_item(task.gas, harvested_amount, item_manifest);

    if remaining_space == harvested_amount {
        TaskResult::Finished
    } else {
        TaskResult::Ongoing
    }
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    item_manifest: Res<'w, ItemManifest>,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static mut ShipTask<HarvestGas>,
            &'static mut Inventory,
            &'static GasHarvester,
        ),
    >,
}

#[derive(SystemParam)]
pub struct LeaveOrbitParams<'w, 's> {
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    signal_writer: MessageWriter<'w, SendSignalCommand>,
}

impl LeaveOrbitParams<'_, '_> {
    /// Makes room for the next ship.
    fn leave_orbit(&mut self, ship: ShipEntity, task: &HarvestGas) -> BevyResult {
        self.interaction_queues
            .get_mut(task.target.into())?
            .finish_interaction(ship, &mut self.signal_writer);
        Ok(())
    }
}

impl TaskLifecycle for HarvestGas {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = LeaveOrbitParams<'static, 'static>;
    type CancellationParams = LeaveOrbitParams<'static, 'static>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !requirements.equipment.can_harvest_gas(ship) {
            return Err(TaskCreationErrorReason::ShipIsNotEquippedForThis);
        }
        let gas_giant = requirements.gas_giants.get(self.target.into());
        if !gas_giant.is_ok_and(|x| x.resources.contains(&self.gas)) {
            return Err(TaskCreationErrorReason::TargetDoesNotProvideThis);
        }
        requirements.find(self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        let target = self.target.into();
        plan.move_to_entity(target)?;
        plan.push(RequestAccess {
            target,
            goal: RequestAccessGoal::PlanetOrbit,
        });
        plan.push(self);
        Ok(())
    }

    fn on_started(
        _ship: ShipEntity,
        task: &mut Self,
        simulation_time: &mut Res<SimulationTime>,
    ) -> BevyResult {
        task.next_update = Some(
            simulation_time
                .now()
                .add_milliseconds(MILLISECONDS_BETWEEN_UPDATES),
        );
        Ok(())
    }

    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let now = params.simulation_time.now();

        params
            .ships
            .par_iter_mut()
            .for_each(|(entity, mut task, mut inventory, harvester)| {
                let result = harvest(
                    &mut task,
                    &mut inventory,
                    now,
                    harvester,
                    &params.item_manifest,
                );
                results.add(entity, result);
            });

        results.into_vec()
    }

    fn on_completed(ship: ShipEntity, task: &Self, params: &mut LeaveOrbitParams) -> BevyResult {
        params.leave_orbit(ship, task)
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        state: CancelledTaskState,
        params: &mut LeaveOrbitParams,
    ) -> BevyResult {
        match state {
            CancelledTaskState::Active => params.leave_orbit(ship, task),
            // We don't have access yet
            CancelledTaskState::Queued => Ok(()),
        }
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![
            move_next_to(self.target),
            RequestAccess {
                target: self.target.into(),
                goal: RequestAccessGoal::PlanetOrbit,
            }
            .into(),
            HarvestGas::new(self.target, self.gas).into(),
        ]
    }

    fn target_position(&self, positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        positions.get(self.target.into()).ok().copied()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::celestials::GasGiant;
    use common::session_data::ship_configs::MOCK_HARVESTING_SHIP_CONFIG_ID;
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use game_data::HYDROGEN_ITEM_ID as HYDROGEN;
    use persistence::data::CelestialKindSaveData;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    const TICKS_PER_SECOND: usize = constants::TICKS_PER_SECOND as usize;

    /// The ships have way more storage space than they'll ever need.
    fn create_app<const SHIPS: usize>() -> (App, Entity, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        universe
            .sectors
            .add(LEFT_SECTOR)
            // Planets need something to orbit around
            .with_celestial(
                SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                    .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
            )
            .with_celestial(SectorCelestialBuilder::new(
                CelestialKindSaveData::GasGiant {
                    resources: vec![HYDROGEN],
                },
                Vec2::new(0.0, 100.0),
            ));
        add_ships(&mut universe, MOCK_HARVESTING_SHIP_CONFIG_ID, SHIPS);

        let mut app = universe.build();
        let planet = single::<GasGiant>(&mut app);
        let ships = find_ships(&mut app);
        for ship in ships {
            set_storage_space(&mut app, ship, HYDROGEN, 10_000);
        }
        (app, planet, ships)
    }

    fn harvest_from(planet: Entity) -> HarvestGas {
        HarvestGas::new(planet.into(), HYDROGEN)
    }

    fn amount_per_second(app: &App, ship: Entity) -> u32 {
        get::<GasHarvester>(app, ship).amount_per_second
    }

    fn ships_in_orbit(app: &App, planet: Entity) -> u32 {
        get::<InteractionQueue>(app, planet).currently_interacting()
    }

    #[test]
    fn creation_adds_everything_that_is_necessary_to_enter_the_orbit() {
        let (mut app, planet, [ship]) = create_app();

        assert_eq!(
            vec!["MoveToEntity", "RequestAccess", "HarvestGas"],
            plan(&mut app, ship, harvest_from(planet))
        );
    }

    #[test]
    fn gas_is_collected_once_per_second() {
        let (mut app, planet, [ship]) = create_app();
        let amount_per_second = amount_per_second(&app, ship);
        execute(&mut app, ship, [harvest_from(planet).into()]);

        for seconds in 0..5 {
            run_ticks(&mut app, TICKS_PER_SECOND - 1);
            assert_eq!(seconds * amount_per_second, stored(&app, ship, HYDROGEN));
            app.update();
            assert_eq!(
                (seconds + 1) * amount_per_second,
                stored(&app, ship, HYDROGEN)
            );
        }
        assert!(is_executing::<HarvestGas>(&app, ship));
    }

    #[test]
    fn full_ships_make_room_for_the_next_one() {
        let goal = RequestAccessGoal::PlanetOrbit;
        let (mut app, planet, [first, second]) = create_app();
        limit_access_to_one_ship(&mut app, planet);
        assert!(request_access(&mut app, first, planet, goal));
        wait_for_access(&mut app, second, planet, goal);

        // There's only space for a single item left during the last cycle
        let storage_space = amount_per_second(&app, first) * 2 + 1;
        set_storage_space(&mut app, first, HYDROGEN, storage_space);
        execute(&mut app, first, [harvest_from(planet).into()]);

        run_ticks(&mut app, TICKS_PER_SECOND * 3 - 1);
        assert!(is_executing::<HarvestGas>(&app, first));
        assert!(!is_idle(&app, second));

        run_ticks(&mut app, 2);
        assert!(is_idle(&app, first));
        assert_eq!(storage_space, stored(&app, first, HYDROGEN));
        assert!(is_idle(&app, second), "It should have been its turn");
        assert_eq!(1, ships_in_orbit(&app, planet));
    }

    #[test]
    fn cancelling_leaves_the_orbit_but_keeps_the_gas() {
        let (mut app, planet, [ship]) = create_app();
        let goal = RequestAccessGoal::PlanetOrbit;
        assert!(request_access(&mut app, ship, planet, goal));
        execute(&mut app, ship, [harvest_from(planet).into()]);
        run_ticks(&mut app, TICKS_PER_SECOND);

        cancel(&mut app, ship);
        run_ticks(&mut app, TICKS_PER_SECOND * 2);

        assert!(is_idle(&app, ship));
        assert_eq!(0, ships_in_orbit(&app, planet));
        assert_eq!(amount_per_second(&app, ship), stored(&app, ship, HYDROGEN));
    }

    #[test]
    fn cancelling_a_queued_task_does_not_free_the_spot_of_another_ship() {
        let (mut app, planet, [first, second]) = create_app();
        let goal = RequestAccessGoal::PlanetOrbit;
        assert!(request_access(&mut app, first, planet, goal));
        execute(
            &mut app,
            second,
            [wait(second), harvest_from(planet).into()],
        );

        abort(&mut app, second);
        app.update();

        assert!(is_idle(&app, second));
        assert_eq!(1, ships_in_orbit(&app, planet));
    }

    #[test]
    fn needs_to_enter_the_orbit_again_after_an_interruption() {
        let (mut app, planet, [ship]) = create_app();
        let goal = RequestAccessGoal::PlanetOrbit;
        assert!(request_access(&mut app, ship, planet, goal));
        execute(&mut app, ship, [harvest_from(planet).into()]);
        run_ticks(&mut app, TICKS_PER_SECOND / 2);

        let sector = sector_of(&app, ship);
        let detour = move_to(sector, Vec2::new(0.0, -100.0));
        command(&mut app, ship, detour, TaskInsertionMode::Prepend);
        app.update();

        assert_eq!(
            vec![
                "MoveToPosition",
                "MoveToEntity",
                "RequestAccess",
                "HarvestGas"
            ],
            planned_tasks(&app, ship)
        );
        assert_eq!(0, ships_in_orbit(&app, planet));

        run_until(&mut app, 2000, "the ship to continue", |app| {
            is_executing::<HarvestGas>(app, ship)
        });
        assert_eq!(1, ships_in_orbit(&app, planet));
        assert_eq!(0, stored(&app, ship, HYDROGEN));
        run_ticks(&mut app, TICKS_PER_SECOND);
        assert_eq!(amount_per_second(&app, ship), stored(&app, ship, HYDROGEN));
    }
}
