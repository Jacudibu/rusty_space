use crate::utility::assignments::Assignments;
use crate::utility::broker::Broker;
use crate::utility::danger::DangerSearch;
use crate::utility::idle_ships::IdleShips;
use crate::utility::task_filters::ShipIsBusyFilter;
use crate::utility::trade_plan::{Income, STOP_COST};
use bevy::platform::collections::HashMap;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::ship_behavior::ShipBehavior;
use common::components::task_kind::TaskKind;
use common::components::{Asteroid, InSector, MineableOres, Owner, SectorContents};
use common::simulation_time::SimulationTime;
use common::types::auto_mine_state::AutoMineState;
use common::types::entity_wrappers::{AsteroidEntity, SectorEntity};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::AutoMineBehavior;
use common::types::ship_tasks::{MineAsteroid, MoveToSector};
use game_data::ItemId;
use navigation::GateNetwork;
use navigation::surrounding_sector_search::{SearchResult, surrounding_sector_search};

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    simulation_time: Res<SimulationTime>,
    mut ships: IdleShips<AutoMineBehavior>,
    busy_miners: Query<&ShipBehavior<AutoMineBehavior>, ShipIsBusyFilter>,
    ores_in_sectors: Query<MineableOres>,
    sector_contents: Query<&SectorContents<Asteroid>>,
    asteroids_in_sectors: Query<(Entity, &InSector<Asteroid>, &Asteroid)>,
    gate_network: GateNetwork,
    all_asteroids: Query<&Asteroid>,
    all_positions: Query<&SectorPosition>,
    owners: Query<&Owner>,
    danger: DangerSearch,
    mut broker: Broker,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let now = simulation_time.now();
    let mut market = None;
    let mut claimed_ore = None;
    let mut found_danger = None;
    let mut ships_without_asteroid = Vec::new();

    // Avoids selecting an asteroid which is close to leaving the sector
    let max_asteroid_age = now.add_milliseconds(15000);

    for mut ship in ships.take_due() {
        let ship_inventory = broker.inventories().inventories.get(ship.entity).unwrap();
        let used_space = ship_inventory.total_used_space();
        let mined_ore = ship_inventory.get(&ship.behavior.mined_ore);
        let is_carrying_ore = mined_ore.is_some_and(|x| x.current > 0);
        let remaining_space = ship_inventory.remaining_space_for(
            &ship.behavior.mined_ore,
            &broker.inventories().item_manifest,
        );

        ship.behavior
            .state
            .flip_task_depending_on_inventory(used_space, remaining_space);

        match ship.behavior.state {
            AutoMineState::Mining => {
                let claimed_ore =
                    claimed_ore.get_or_insert_with(|| count_claimed_ore(&broker, &all_asteroids));
                let danger = found_danger.get_or_insert_with(|| danger.find());
                let is_safe = owners
                    .get(ship.entity)
                    .is_ok_and(|x| !danger.threatens(x.faction_id, ship.position.sector));
                let asteroids = sector_contents
                    .get(ship.position.sector.into())
                    .into_iter()
                    .filter(|_| is_safe)
                    .flat_map(|x| x.iter())
                    .filter_map(|entity| Some((entity, all_asteroids.get(entity.into()).ok()?)))
                    .filter(|(_, asteroid)| {
                        asteroid.ore_item_id == ship.behavior.mined_ore
                            && max_asteroid_age.has_not_passed(&asteroid.despawn_timestamp)
                    });

                if let Some(asteroid) = find_best_asteroid(
                    asteroids,
                    &all_positions,
                    claimed_ore,
                    ship.position,
                    remaining_space,
                ) {
                    claimed_ore.add(asteroid, remaining_space);
                    task_writer.write(InsertTaskIntoQueueCommand {
                        entity: ship.entity,
                        task: MineAsteroid::new(asteroid).into(),
                        insertion_mode: TaskInsertionMode::Append,
                    });
                } else {
                    ships_without_asteroid.push((ship, remaining_space));
                }
            }
            AutoMineState::Trading => {
                let market = market.get_or_insert_with(|| broker.create_market());
                let is_selling = broker.sell_cargo(market, ship.entity);
                if !is_selling && !is_carrying_ore {
                    // Nobody wants the rest of our cargo right now, but that's no reason to stop working.
                    ship.behavior.state = AutoMineState::Mining;
                }
            }
        }
    }

    let Some(claimed_ore) = claimed_ore.filter(|_| !ships_without_asteroid.is_empty()) else {
        return;
    };

    // There's nothing left for these in their current sector, so they have to go somewhere else.
    let danger = found_danger.unwrap_or_default();
    let mut unclaimed_ore =
        count_unclaimed_ore(asteroids_in_sectors, &claimed_ore, &broker, &busy_miners);
    for (ship, remaining_space) in ships_without_asteroid {
        let ore = ship.behavior.mined_ore;
        let owner = owners.get(ship.entity).ok();
        let Some(sector) = find_best_sector(
            &ores_in_sectors,
            &unclaimed_ore,
            &gate_network,
            ship.position.sector,
            ore,
            remaining_space,
            |sector| owner.is_none_or(|x| !danger.threatens(x.faction_id, sector)),
        ) else {
            continue;
        };

        *unclaimed_ore.entry((sector, ore)).or_default() -= remaining_space as i64;
        task_writer.write(InsertTaskIntoQueueCommand {
            entity: ship.entity,
            task: MoveToSector { sector }.into(),
            insertion_mode: TaskInsertionMode::Append,
        });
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

/// How much ore there is in each sector, without the share of everyone who is already mining there or on the way.
/// That's a negative number if there are more miners than necessary.
#[must_use]
fn count_unclaimed_ore(
    asteroids: Query<(Entity, &InSector<Asteroid>, &Asteroid)>,
    claimed_ore: &Assignments,
    broker: &Broker,
    busy_miners: &Query<&ShipBehavior<AutoMineBehavior>, ShipIsBusyFilter>,
) -> HashMap<(SectorEntity, ItemId), i64> {
    let mut result = HashMap::new();
    for (entity, in_sector, asteroid) in &asteroids {
        let ore = asteroid
            .ore_remaining
            .saturating_sub(claimed_ore.get(entity));
        *result
            .entry((in_sector.sector(), asteroid.ore_item_id))
            .or_default() += ore as i64;
    }

    let inventories = broker.inventories();
    for (ship, queue) in broker.task_queues() {
        // Miners without any plans for the time after their last gate are going to look for an asteroid over there.
        if let Some(TaskKind::UseGate { data }) = queue.kinds().last()
            && let Ok(behavior) = busy_miners.get(ship)
            && let Ok(inventory) = inventories.inventories.get(ship)
        {
            let ore = behavior.mined_ore;
            let space = inventory.remaining_space_for(&ore, &inventories.item_manifest);
            *result.entry((data.exit_sector, ore)).or_default() -= space as i64;
        }
    }
    result
}

/// Finds the asteroid that yields the most ore per travel time, after everyone else took their share.
/// All of them need to be in the same sector as the ship.
#[must_use]
fn find_best_asteroid<'a>(
    asteroids: impl Iterator<Item = (AsteroidEntity, &'a Asteroid)>,
    all_positions: &Query<&SectorPosition>,
    claimed_ore: &Assignments,
    ship_position: &SectorPosition,
    remaining_space: u32,
) -> Option<AsteroidEntity> {
    let mut best_income = Income::NONE;
    let mut best_asteroid = None;

    for (entity, asteroid) in asteroids {
        let Ok(position) = all_positions.get(entity.into()) else {
            continue;
        };

        let unclaimed_ore = asteroid
            .ore_remaining
            .saturating_sub(claimed_ore.get(entity));
        let ore = unclaimed_ore.min(remaining_space);
        let distance = position
            .local_position
            .distance(ship_position.local_position) as u32;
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

/// Finds the sector that yields the most ore per travel time, after everyone else took their share.
///
/// Sectors usually have more than enough ore for a single ship. If there are several ones within the same distance,
/// the one with the most ore is preferred, so everyone ends up somewhere else.
#[must_use]
fn find_best_sector(
    ores_in_sectors: &Query<MineableOres>,
    unclaimed_ore: &HashMap<(SectorEntity, ItemId), i64>,
    gate_network: &GateNetwork,
    from: SectorEntity,
    ore: ItemId,
    remaining_space: u32,
    is_safe: impl Fn(SectorEntity) -> bool,
) -> Option<SectorEntity> {
    let nearby_sectors = surrounding_sector_search(
        gate_network,
        from,
        1,
        u8::MAX, // TODO: Should be limited
        ores_in_sectors,
        |x| x.iter().any(|x| x == ore),
    );

    // The closest ones come first
    let mut best: Option<(Income, u8, i64, SectorEntity)> = None;
    for SearchResult {
        sector, distance, ..
    } in nearby_sectors
    {
        if !is_safe(sector) {
            continue;
        }
        let unclaimed_ore = unclaimed_ore.get(&(sector, ore)).copied().unwrap_or(0);
        let yielded_ore = unclaimed_ore.clamp(0, remaining_space as i64) as u64;
        // Stopping somewhere takes about as long as passing through an entire sector
        let income = Income::new(yielded_ore, distance as u32 * STOP_COST, 1);

        let is_better = best.is_none_or(|(best_income, best_distance, most_ore, _)| {
            income.is_better_than(&best_income)
                || (!best_income.is_better_than(&income)
                    && distance == best_distance
                    && unclaimed_ore > most_ore)
        });
        if is_better {
            best = Some((income, distance, unclaimed_ore, sector));
        }
    }

    best.map(|(_, _, _, sector)| sector)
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
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::map_layout::MapLayout;
    use common::types::persistent_entity_id::ComponentWithPersistentId;
    use common::types::ship_behaviors::AutoMineBehavior;
    use game_data::{IRON_ORE_ITEM_ID as IRON, SILICA_ITEM_ID};
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    /// Miners prefer the first ones if there's no other difference.
    const SURROUNDING_SECTORS: [Hex; 6] = [
        Hex::new(-1, 0),
        Hex::new(-1, 1),
        Hex::new(0, -1),
        Hex::new(0, 1),
        Hex::new(1, -1),
        Hex::new(1, 0),
    ];
    const SECTOR_FURTHER_AWAY: Hex = Hex::new(2, 0);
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
        start(app, ships, AutoMineState::Mining);
    }

    fn start(app: &mut App, ships: &[Entity], state: AutoMineState) {
        for ship in ships {
            let behavior = AutoMineBehavior {
                mined_ore: IRON,
                state,
            };
            app.world_mut()
                .entity_mut(*ship)
                .insert(ShipBehavior::new(behavior, SimulationTimestamp::MIN));
        }
        app.update();
    }

    /// The amount of miners for each of the asteroids.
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
            .flat_map(|x| x.kinds())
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

    #[test]
    fn miners_find_asteroid_belts() {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO);
        let sector = universe.sectors.add(RIGHT_SECTOR).with_celestial(star);
        sector.with_asteroid_belt(iron_asteroid_belt(200.0, &[500]));
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-350.0, 0.0));
        add_ships(&mut universe, MOCK_MINING_SHIP_CONFIG_ID, 1);
        let mut app = universe.build();
        let [ship] = find_ships(&mut app);

        start_mining(&mut app, &[ship]);
        assert_eq!(vec!["MoveToEntity", "UseGate"], planned_tasks(&app, ship));
    }

    #[test]
    fn miners_wait_until_somebody_wants_their_ore() {
        let (mut app, [ship]) = create_app(&[(200, CLOSE)]);
        give(&mut app, ship, IRON, 1);
        start(&mut app, &[ship], AutoMineState::Trading);
        run_ticks(&mut app, 100);
        assert!(is_idle(&app, ship));
    }

    /// They might have been traders before.
    #[test]
    fn cargo_that_nobody_wants_does_not_stop_ships_from_mining() {
        let (mut app, [ship]) = create_app(&[(200, CLOSE)]);
        give(&mut app, ship, SILICA_ITEM_ID, 1);
        start(&mut app, &[ship], AutoMineState::Trading);
        run_ticks(&mut app, 100);
        assert_eq!([1], miners(&mut app));
        assert_eq!(1, stored(&app, ship, SILICA_ITEM_ID));
    }

    /// There's nothing to mine in the center. It's surrounded by six sectors, each of which has the provided amount of ore,
    /// and there's another one behind the last of them.
    fn create_app_with_surrounding_sectors<const SHIPS: usize>(
        ore: [u32; 6],
        ore_further_away: u32,
    ) -> (App, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        universe.sectors.add(Hex::ZERO);
        let mut gate = |from: Hex, to: Hex| {
            let direction = MapLayout::default().hex_layout.hex_to_world_pos(to - from);
            let position = direction.normalize() * 250.0;
            universe.gate_pairs.add(
                LocalHexPosition::new(from, position),
                LocalHexPosition::new(to, -position),
            );
        };
        for sector in SURROUNDING_SECTORS {
            gate(Hex::ZERO, sector);
        }
        gate(SURROUNDING_SECTORS[5], SECTOR_FURTHER_AWAY);

        let sectors = SURROUNDING_SECTORS.into_iter().zip(ore);
        for (sector, ore) in sectors.chain([(SECTOR_FURTHER_AWAY, ore_further_away)]) {
            universe
                .sectors
                .add(sector)
                .with_asteroids(stationary_iron_asteroid(ore, Vec2::ZERO));
        }

        add_ships(&mut universe, MOCK_MINING_SHIP_CONFIG_ID, SHIPS);
        for ship in &mut universe.ships.data {
            ship.position = LocalHexPosition::new(Hex::ZERO, Vec2::ZERO);
        }

        let mut app = universe.build();
        let ships = find_ships(&mut app);
        for ship in ships {
            set_storage_space(&mut app, ship, IRON, 100);
        }
        (app, ships)
    }

    /// The amount of miners which are on their way to each of the surrounding sectors, and to the one behind them.
    fn destinations(app: &mut App) -> ([usize; 6], usize) {
        let world = app.world_mut();
        let sectors: Vec<Entity> = world
            .query::<&TaskQueue>()
            .iter(world)
            .filter_map(|x| match x.kinds().last() {
                Some(TaskKind::UseGate { data }) => Some(data.exit_sector.into()),
                _ => None,
            })
            .collect();
        let mut count = |sector| {
            let sector = find_sector(app, sector);
            sectors.iter().filter(|x| **x == sector).count()
        };
        (
            SURROUNDING_SECTORS.map(&mut count),
            count(SECTOR_FURTHER_AWAY),
        )
    }

    #[test]
    fn miners_spread_out_over_all_sectors_with_the_same_distance() {
        let (mut app, ships) = create_app_with_surrounding_sectors::<18>([5000; 6], 5000);
        start_mining(&mut app, &ships);
        assert_eq!(([3; 6], 0), destinations(&mut app));
    }

    #[test]
    fn miners_leave_sectors_to_those_who_were_there_first() {
        let ore = [200, 200, 0, 0, 0, 100];
        let (mut app, ships) = create_app_with_surrounding_sectors::<7>(ore, 5000);
        start_mining(&mut app, &ships);
        assert_eq!(([2, 2, 0, 0, 0, 1], 2), destinations(&mut app));
    }

    #[test]
    fn miners_that_are_already_on_their_way_to_a_sector_are_taken_into_account() {
        let ore = [100, 100, 0, 0, 0, 0];
        let (mut app, [first, second]) = create_app_with_surrounding_sectors(ore, 0);
        start_mining(&mut app, &[second]);
        assert_eq!(([1, 0, 0, 0, 0, 0], 0), destinations(&mut app));
        start_mining(&mut app, &[first]);
        assert_eq!(([1, 1, 0, 0, 0, 0], 0), destinations(&mut app));
    }

    #[test]
    fn miners_that_are_already_mining_in_a_sector_are_taken_into_account() {
        let ore = [100, 100, 0, 0, 0, 0];
        let (mut app, [first, second]) = create_app_with_surrounding_sectors(ore, 0);
        start_mining(&mut app, &[first]);
        run_until(&mut app, 1000, "the first miner to arrive", |app| {
            miners::<7>(app).contains(&1)
        });
        assert_eq!(([0; 6], 0), destinations(&mut app));

        start_mining(&mut app, &[second]);
        assert_eq!(([0, 1, 0, 0, 0, 0], 0), destinations(&mut app));
    }

    #[test]
    fn miners_avoid_sectors_which_are_almost_empty() {
        let (mut app, ships) = create_app_with_surrounding_sectors::<1>([0, 10, 10, 0, 0, 0], 100);
        start_mining(&mut app, &ships);
        assert_eq!(([0; 6], 1), destinations(&mut app));
    }
}
