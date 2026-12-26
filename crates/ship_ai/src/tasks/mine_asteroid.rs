use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_next_to;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{Asteroid, AsteroidMiner, Ship, SimulationScale};
use common::constants;
use common::constants::BevyResult;
use common::events::AsteroidWasFullyMinedEvent;
use common::simulation_time::{CurrentSimulationTimestamp, Milliseconds, SimulationTime};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MineAsteroid;
use economy::Inventory;
use game_data::ItemManifest;

const MILLISECONDS_BETWEEN_UPDATES: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

/// Moves ore from the asteroid into the inventory in case it's time for the next update.
fn mine(
    task: &mut MineAsteroid,
    inventory: &mut Inventory,
    now: CurrentSimulationTimestamp,
    asteroid: &mut Asteroid,
    miner: &AsteroidMiner,
    item_manifest: &ItemManifest,
) -> TaskResult {
    let Some(next_update) = &mut task.next_update else {
        return TaskResult::Ongoing;
    };
    if now.has_not_passed(*next_update) {
        return TaskResult::Ongoing;
    }
    next_update.add_milliseconds(MILLISECONDS_BETWEEN_UPDATES);

    let remaining_space = inventory.remaining_space_for(&asteroid.ore_item_id, item_manifest);
    let mined_amount = miner
        .amount_per_second
        .min(remaining_space)
        .min(asteroid.ore_remaining);

    asteroid.ore_remaining -= mined_amount;
    inventory.add_item(asteroid.ore_item_id, mined_amount, item_manifest);

    if asteroid.ore_remaining == 0 || remaining_space == mined_amount {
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
            &'static Ship,
            &'static mut ShipTask<MineAsteroid>,
            &'static mut Inventory,
            &'static AsteroidMiner,
        ),
    >,
    asteroids: Query<'w, 's, (&'static mut Asteroid, &'static mut SimulationScale)>,
    asteroid_was_fully_mined_writer: MessageWriter<'w, AsteroidWasFullyMinedEvent>,
}

impl TaskLifecycle for MineAsteroid {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !requirements.equipment.can_mine_asteroids(ship) {
            return Err(TaskCreationErrorReason::ShipIsNotEquippedForThis);
        }
        requirements.find(self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.move_to_entity(self.target.into())?;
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

    /// This isn't parallelized on purpose: Multiple ships may mine the same asteroid at the same time,
    /// and all of them need to know how much ore the others have left for them.
    /// That's also why the order of ships has to be the same on every machine.
    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let now = params.simulation_time.now();
        let mut results = Vec::new();
        let ships = params
            .ships
            .iter_mut()
            .sort_unstable_by_key::<&Ship, _>(|x| x.id());

        for (entity, _, mut task, mut inventory, miner) in ships {
            let Ok((mut asteroid, mut scale)) = params.asteroids.get_mut(task.target.into()) else {
                // Asteroid must have despawned
                results.push((entity.into(), TaskResult::Finished));
                continue;
            };

            let ore_before = asteroid.ore_remaining;
            let result = mine(
                &mut task,
                &mut inventory,
                now,
                &mut asteroid,
                miner,
                &params.item_manifest,
            );

            if asteroid.ore_remaining < ore_before {
                scale.scale = asteroid.scale_depending_on_current_ore_volume();

                if asteroid.ore_remaining == 0 {
                    params
                        .asteroid_was_fully_mined_writer
                        .write(AsteroidWasFullyMinedEvent {
                            asteroid: task.target,
                        });
                }
            }

            if result != TaskResult::Ongoing {
                results.push((entity.into(), result));
            }
        }

        results
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![
            move_next_to(self.target),
            MineAsteroid::new(self.target).into(),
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
    use bevy::ecs::message::Messages;
    use bevy::prelude::{App, Vec2};
    use common::components::{DespawningAsteroid, InSector};
    use common::session_data::ship_configs::MOCK_MINING_SHIP_CONFIG_ID;
    use common::simulation_time::SimulationTimestamp;
    use game_data::IRON_ORE_ITEM_ID as IRON;

    const TICKS_PER_SECOND: usize = constants::TICKS_PER_SECOND as usize;

    /// The ship has way more storage space than it'll ever need.
    fn create_app(ore: u32) -> (App, Entity, Entity) {
        let mut universe = create_test_app();
        universe
            .sectors
            .add(LEFT_SECTOR)
            .with_asteroids(stationary_iron_asteroid(ore, Vec2::new(0.0, 100.0)));
        add_ships(&mut universe, MOCK_MINING_SHIP_CONFIG_ID, 1);

        let mut app = universe.build();
        let asteroid = single::<Asteroid>(&mut app);
        let [ship] = find_ships(&mut app);
        set_storage_space(&mut app, ship, IRON, 10_000);
        (app, asteroid, ship)
    }

    fn mine_from(asteroid: Entity) -> MineAsteroid {
        MineAsteroid::new(asteroid.into())
    }

    fn amount_per_second(app: &App, ship: Entity) -> u32 {
        get::<AsteroidMiner>(app, ship).amount_per_second
    }

    fn fully_mined_asteroids(app: &App) -> Vec<Entity> {
        let messages = app
            .world()
            .resource::<Messages<AsteroidWasFullyMinedEvent>>();
        messages
            .get_cursor()
            .read(messages)
            .map(|x| x.asteroid.into())
            .collect()
    }

    #[test]
    fn creation_moves_to_the_asteroid_first() {
        let (mut app, asteroid, ship) = create_app(100);

        assert_eq!(
            vec!["MoveToEntity", "MineAsteroid"],
            plan(&mut app, ship, mine_from(asteroid))
        );
    }

    #[test]
    fn creation_fails_if_the_asteroid_is_already_fading_out() {
        let (mut app, asteroid, ship) = create_app(100);
        app.world_mut()
            .entity_mut(asteroid)
            .remove::<InSector<Asteroid>>()
            .insert(DespawningAsteroid {
                despawn_at: SimulationTimestamp::MAX,
            });

        assert!(plan(&mut app, ship, mine_from(asteroid)).is_empty());
    }

    #[test]
    fn ore_is_transferred_once_per_second() {
        let (mut app, asteroid, ship) = create_app(400);
        let amount_per_second = amount_per_second(&app, ship);
        execute(&mut app, ship, [mine_from(asteroid).into()]);

        for seconds in 0..5 {
            run_ticks(&mut app, TICKS_PER_SECOND - 1);
            assert_eq!(seconds * amount_per_second, stored(&app, ship, IRON));
            let previous_scale = get::<SimulationScale>(&app, asteroid).scale;

            app.update();
            let expected = (seconds + 1) * amount_per_second;
            assert_eq!(expected, stored(&app, ship, IRON));
            assert_eq!(
                400 - expected,
                get::<Asteroid>(&app, asteroid).ore_remaining
            );
            assert!(get::<SimulationScale>(&app, asteroid).scale < previous_scale);
        }
        assert!(is_executing::<MineAsteroid>(&app, ship));
        assert!(fully_mined_asteroids(&app).is_empty());
    }

    #[test]
    fn finishes_once_the_ship_is_full() {
        let (mut app, asteroid, ship) = create_app(400);
        // There's only space for a single item left during the last cycle
        let storage_space = amount_per_second(&app, ship) * 2 + 1;
        set_storage_space(&mut app, ship, IRON, storage_space);
        execute(&mut app, ship, [mine_from(asteroid).into(), wait(ship)]);

        run_ticks(&mut app, TICKS_PER_SECOND * 3 - 1);
        assert!(is_executing::<MineAsteroid>(&app, ship));
        app.update();

        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
        assert_eq!(storage_space, stored(&app, ship, IRON));
        assert_eq!(
            400 - storage_space,
            get::<Asteroid>(&app, asteroid).ore_remaining
        );
    }

    #[test]
    fn finishes_once_the_asteroid_is_empty() {
        let (mut app, asteroid, ship) = create_app(1);
        let ore = amount_per_second(&app, ship) + 1;
        app.world_mut()
            .get_mut::<Asteroid>(asteroid)
            .unwrap()
            .ore_remaining = ore;
        execute(&mut app, ship, [mine_from(asteroid).into(), wait(ship)]);

        run_ticks(&mut app, TICKS_PER_SECOND * 2 - 1);
        assert!(is_executing::<MineAsteroid>(&app, ship));
        assert!(fully_mined_asteroids(&app).is_empty());
        app.update();

        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
        assert_eq!(ore, stored(&app, ship, IRON));
        assert_eq!(vec![asteroid], fully_mined_asteroids(&app));
    }

    /// Asteroids regularly leave their sector, so ships should just carry on with whatever they've got.
    #[test]
    fn finishes_if_the_asteroid_has_despawned() {
        let (mut app, asteroid, ship) = create_app(400);
        execute(&mut app, ship, [mine_from(asteroid).into(), wait(ship)]);
        run_ticks(&mut app, TICKS_PER_SECOND);

        app.world_mut().entity_mut(asteroid).despawn();
        app.update();

        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
        assert_eq!(amount_per_second(&app, ship), stored(&app, ship, IRON));
    }

    #[test]
    fn cancelling_keeps_the_ore() {
        let (mut app, asteroid, ship) = create_app(400);
        execute(&mut app, ship, [mine_from(asteroid).into()]);
        run_ticks(&mut app, TICKS_PER_SECOND);

        cancel(&mut app, ship);
        run_ticks(&mut app, TICKS_PER_SECOND * 2);

        assert!(is_idle(&app, ship));
        assert_eq!(amount_per_second(&app, ship), stored(&app, ship, IRON));
    }

    #[test]
    fn needs_to_return_to_the_asteroid_after_an_interruption() {
        let mut task = mine_from(Entity::PLACEHOLDER);
        task.next_update = Some(1234.into());
        let tasks = task.create_tasks_to_resume();

        assert_eq!(vec!["MoveToEntity", "MineAsteroid"], names(&tasks));
        // Otherwise, the time it took to get back there would yield ore as well
        assert!(matches!(
            tasks.last(),
            Some(TaskKind::MineAsteroid { data }) if data.next_update.is_none()
        ));
    }
}
