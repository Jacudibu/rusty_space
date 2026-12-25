use crate::utility::assignments::Assignments;
use crate::utility::broker::Broker;
use crate::utility::idle_ships::IdleShips;
use crate::utility::trade_plan::Income;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Entity, MessageWriter, Query, Res, Vec2};
use common::components::task_kind::TaskKind;
use common::components::{Asteroid, InSector, SectorContents, SectorWithAsteroids};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::simulation_time::SimulationTime;
use common::simulation_transform::SimulationTransform;
use common::types::auto_mine_state::AutoMineState;
use common::types::entity_wrappers::{AsteroidEntity, SectorEntity};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::ship_behaviors::AutoMineBehavior;
use common::types::ship_tasks::{MineAsteroid, MoveToSector};
use game_data::ItemId;
use pathfinding::GateNetwork;

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    simulation_time: Res<SimulationTime>,
    mut ships: IdleShips<AutoMineBehavior>,
    all_sectors_with_asteroids: Query<&SectorWithAsteroids>,
    sector_contents: Query<&SectorContents<Asteroid>>,
    asteroids_in_sectors: Query<(&InSector<Asteroid>, &Asteroid)>,
    gate_network: GateNetwork,
    all_transforms: Query<&SimulationTransform>,
    all_asteroids: Query<&Asteroid>,
    mut broker: Broker,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let now = simulation_time.now();
    let mut market = None;
    let mut claimed_ore = None;
    let mut asteroid_counts = None;

    // Avoids selecting an asteroid which is close to leaving the sector
    let max_asteroid_age = now.add_milliseconds(15000);

    for mut ship in ships.take_due() {
        let ship_inventory = broker.inventories().inventories.get(ship.entity).unwrap();
        let used_space = ship_inventory.total_used_space();
        let remaining_space = ship_inventory.remaining_space_for(
            &ship.behavior.mined_ore,
            &broker.inventories().item_manifest,
        );

        ship.behavior
            .state
            .flip_task_depending_on_inventory(used_space, remaining_space);

        match ship.behavior.state {
            AutoMineState::Mining => {
                if let Ok(contents) = sector_contents.get(ship.in_sector.sector().into()) {
                    let ship_pos = all_transforms.get(ship.entity).unwrap().translation;
                    let claimed_ore = claimed_ore
                        .get_or_insert_with(|| count_claimed_ore(&broker, &all_asteroids));

                    let asteroids = contents
                        .iter()
                        .filter_map(|entity| Some((entity, all_asteroids.get(entity.into()).ok()?)))
                        .filter(|(_, asteroid)| {
                            asteroid.ore_item_id == ship.behavior.mined_ore
                                && max_asteroid_age.has_not_passed(&asteroid.despawn_timestamp)
                        });
                    if let Some(asteroid) = find_best_asteroid(
                        asteroids,
                        &all_transforms,
                        claimed_ore,
                        ship_pos,
                        remaining_space,
                    ) {
                        claimed_ore.add(asteroid, remaining_space);
                        task_writer.write(InsertTaskIntoQueueCommand {
                            entity: ship.entity,
                            task: MineAsteroid::new(asteroid).into(),
                            insertion_mode: TaskInsertionMode::Append,
                        });
                        continue;
                    }
                }

                // There's nothing left for us in the current sector, go somewhere else!
                let asteroid_counts =
                    asteroid_counts.get_or_insert_with(|| count_asteroids(asteroids_in_sectors));
                let Some(target_sector) = find_nearby_sector_with_asteroids(
                    &all_sectors_with_asteroids,
                    asteroid_counts,
                    &gate_network,
                    ship.in_sector.sector(),
                    &ship.behavior.mined_ore,
                ) else {
                    continue;
                };

                task_writer.write(InsertTaskIntoQueueCommand {
                    entity: ship.entity,
                    task: MoveToSector {
                        sector: target_sector,
                    }
                    .into(),
                    insertion_mode: TaskInsertionMode::Append,
                });
            }
            AutoMineState::Trading => {
                let market = market.get_or_insert_with(|| broker.create_market());
                broker.sell_cargo(market, ship.entity);
            }
        }
    }
}

/// Every miner is going to take as much ore as it's able to carry.
#[must_use]
fn count_claimed_ore(broker: &Broker, all_asteroids: &Query<&Asteroid>) -> Assignments {
    let inventories = broker.inventories();
    Assignments::from_tasks(broker.task_queues(), |ship, task| {
        let TaskKind::MineAsteroid { data } = task else {
            return None;
        };
        let asteroid = all_asteroids.get(data.target.into()).ok()?;
        let inventory = inventories.inventories.get(ship).ok()?;
        let space =
            inventory.remaining_space_for(&asteroid.ore_item_id, &inventories.item_manifest);
        Some((data.target.into(), space))
    })
}

/// How many asteroids of each kind are inside the sectors right now.
#[must_use]
fn count_asteroids(
    asteroids: Query<(&InSector<Asteroid>, &Asteroid)>,
) -> HashMap<(SectorEntity, ItemId), usize> {
    let mut result = HashMap::new();
    for (in_sector, asteroid) in &asteroids {
        *result
            .entry((in_sector.sector(), asteroid.ore_item_id))
            .or_default() += 1;
    }
    result
}

/// Finds the asteroid that yields the most ore per travel time, after everyone else took their share.
#[must_use]
fn find_best_asteroid<'a>(
    asteroids: impl Iterator<Item = (AsteroidEntity, &'a Asteroid)>,
    all_transforms: &Query<&SimulationTransform>,
    claimed_ore: &Assignments,
    ship_pos: Vec2,
    remaining_space: u32,
) -> Option<AsteroidEntity> {
    let mut best_income = Income::NONE;
    let mut best_asteroid = None;

    for (entity, asteroid) in asteroids {
        let Ok(transform) = all_transforms.get(entity.into()) else {
            continue;
        };

        let unclaimed_ore = asteroid
            .ore_remaining
            .saturating_sub(claimed_ore.get(entity));
        let ore = unclaimed_ore.min(remaining_space);
        let distance = transform.translation.distance(ship_pos) as u32;
        let income = Income::new(ore as u64, distance, 1);

        // Asteroids aren't in the same order on every machine
        let is_better = income.is_better_than(&best_income)
            || (!best_income.is_better_than(&income)
                && best_asteroid.is_some_and(|(id, _)| asteroid.id() < id));
        if is_better {
            best_income = income;
            best_asteroid = Some((asteroid.id(), entity));
        }
    }

    best_asteroid.map(|(_, entity)| entity)
}

#[must_use]
fn find_nearby_sector_with_asteroids(
    all_sectors_with_asteroids: &Query<&SectorWithAsteroids>,
    asteroid_counts: &HashMap<(SectorEntity, ItemId), usize>,
    gate_network: &GateNetwork,
    from: SectorEntity,
    requested_material: &ItemId,
) -> Option<SectorEntity> {
    let nearby_sectors_with_asteroids =
        pathfinding::surrounding_sector_search::surrounding_sector_search(
            gate_network,
            from,
            1,
            u8::MAX, // TODO: Should be limited
            all_sectors_with_asteroids,
            |x| x.asteroid_types().contains(requested_material),
        );

    let target_sector = nearby_sectors_with_asteroids.iter().min_by_key(|item| {
        let asteroid_data = all_sectors_with_asteroids.get(item.sector.into()).unwrap();

        let asteroid_count = asteroid_counts.get(&(item.sector, *requested_material));
        let health = asteroid_data.remaining_percentage(
            requested_material,
            asteroid_count.copied().unwrap_or_default(),
        );
        let distance = item.distance as u32;

        if health > 0.4 {
            distance
        } else {
            distance * 10 * distance + ((1.0 - health.powi(2)) * 100.0) as u32
        }
    })?;

    Some(target_sector.sector)
}

#[must_use]
pub fn entity_distance_to_ship_squared<T>(
    all_transforms: &Query<&SimulationTransform>,
    ship_pos: Vec2,
    a: T,
) -> u32
where
    T: Into<Entity>,
{
    all_transforms
        .get(a.into())
        .unwrap()
        .translation
        .distance_squared(ship_pos) as u32
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, Vec2};
    use common::components::Asteroid;
    use common::components::ship_behavior::ShipBehavior;
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::session_data::ship_configs::MOCK_MINING_SHIP_CONFIG_ID;
    use common::simulation_time::SimulationTimestamp;
    use common::types::auto_mine_state::AutoMineState;
    use common::types::persistent_entity_id::ComponentWithPersistentId;
    use common::types::ship_behaviors::AutoMineBehavior;
    use game_data::IRON_ORE_ITEM_ID as IRON;

    const CLOSE: Vec2 = Vec2::new(0.0, 100.0);
    const FAR_AWAY: Vec2 = Vec2::new(0.0, -400.0);

    /// Asteroids are described by their amount of ore and their position.
    /// All ships start in the center of the left sector, and each of them is able to carry 100 pieces of ore.
    fn create_app<const SHIPS: usize>(asteroids: &[(u32, Vec2)]) -> (App, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        let mut builder = stationary_iron_asteroid(0, Vec2::ZERO);
        builder.live_asteroids.clear();
        for (ore, position) in asteroids {
            let mut asteroid = stationary_iron_asteroid(*ore, *position);
            builder.live_asteroids.append(&mut asteroid.live_asteroids);
        }
        universe.sectors.add(LEFT_SECTOR).with_asteroids(builder);
        universe
            .sectors
            .add(RIGHT_SECTOR)
            .with_asteroids(stationary_iron_asteroid(500, Vec2::ZERO));
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));

        add_ships(&mut universe, MOCK_MINING_SHIP_CONFIG_ID, SHIPS);
        for ship in &mut universe.ships.data {
            ship.position.local_position = Vec2::ZERO;
        }

        let mut app = universe.build();
        let ships = find_ships(&mut app);
        for ship in ships {
            set_storage_space(&mut app, ship, IRON, 100);
        }
        (app, ships)
    }

    fn start_mining(app: &mut App, ships: &[Entity]) {
        for ship in ships {
            let behavior = AutoMineBehavior {
                mined_ore: IRON,
                state: AutoMineState::Mining,
            };
            app.world_mut()
                .entity_mut(*ship)
                .insert(ShipBehavior::new(behavior, SimulationTimestamp::MIN));
        }
        app.update();
    }

    /// The amount of miners for each of the asteroids inside the left sector.
    fn miners<const ASTEROIDS: usize>(app: &mut App) -> [usize; ASTEROIDS] {
        let world = app.world_mut();
        let mut asteroids: Vec<_> = world
            .query::<(Entity, &Asteroid)>()
            .iter(world)
            .map(|(entity, x)| (x.id(), entity))
            .collect();
        asteroids.sort();

        let targets: Vec<Entity> = world
            .query::<&TaskQueue>()
            .iter(world)
            .flat_map(|x| x.iter())
            .filter_map(|x| match x {
                TaskKind::MineAsteroid { data } => Some(data.target.into()),
                _ => None,
            })
            .collect();
        std::array::from_fn(|i| targets.iter().filter(|x| **x == asteroids[i].1).count())
    }

    #[test]
    fn miners_prefer_the_closest_asteroid() {
        let (mut app, ships) = create_app::<1>(&[(200, FAR_AWAY), (200, CLOSE)]);
        start_mining(&mut app, &ships);
        assert_eq!([0, 1], miners(&mut app));
    }

    #[test]
    fn miners_leave_asteroids_to_those_who_were_there_first() {
        // Each asteroid only has enough ore for two ships
        let (mut app, ships) = create_app::<3>(&[(200, FAR_AWAY), (200, CLOSE)]);
        start_mining(&mut app, &ships);
        assert_eq!([1, 2], miners(&mut app));
    }

    #[test]
    fn miners_that_are_already_on_their_way_are_taken_into_account() {
        let (mut app, [first, second]) = create_app(&[(100, FAR_AWAY), (100, CLOSE)]);
        start_mining(&mut app, &[first]);
        assert_eq!([0, 1], miners(&mut app));
        start_mining(&mut app, &[second]);
        assert_eq!([1, 1], miners(&mut app));
    }

    #[test]
    fn miners_avoid_asteroids_which_are_almost_empty() {
        let (mut app, ships) = create_app::<1>(&[(200, FAR_AWAY), (10, CLOSE)]);
        start_mining(&mut app, &ships);
        assert_eq!([1, 0], miners(&mut app));
    }

    #[test]
    fn miners_look_for_another_sector_if_everything_has_been_claimed() {
        let (mut app, ships) = create_app::<3>(&[(100, FAR_AWAY), (100, CLOSE)]);
        start_mining(&mut app, &ships);
        assert_eq!([1, 1], miners(&mut app));
        assert_eq!(
            vec!["MoveToEntity", "UseGate"],
            planned_tasks(&app, ships[2])
        );
    }
}
