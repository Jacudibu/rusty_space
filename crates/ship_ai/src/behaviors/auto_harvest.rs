use crate::utility::assignments::Assignments;
use crate::utility::broker::Broker;
use crate::utility::danger::DangerSearch;
use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{Entity, MessageWriter, Query};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::celestials::{Celestial, GasGiant};
use common::components::interaction_queue::InteractionQueue;
use common::components::task_kind::TaskKind;
use common::components::{Engine, GasHarvester, Owner};
use common::types::auto_mine_state::AutoMineState;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::AutoHarvestBehavior;
use common::types::ship_tasks::HarvestGas;
use game_data::ItemId;
use navigation::Distances;

pub fn handle_idle_ships(
    mut ships: IdleShips<AutoHarvestBehavior>,
    all_gas_giants: Query<(Entity, &Celestial, &GasGiant, &InteractionQueue)>,
    equipment: Query<(&GasHarvester, &Engine, &Owner)>,
    danger: DangerSearch,
    mut broker: Broker,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let mut market = None;
    let mut harvesters = None;
    let mut found_danger = None;

    for mut ship in ships.take_due() {
        let ship_inventory = broker.inventories().inventories.get(ship.entity).unwrap();
        let used_space = ship_inventory.total_used_space();
        let harvested_gas = ship_inventory.get(&ship.behavior.harvested_gas);
        let is_carrying_gas = harvested_gas.is_some_and(|x| x.current > 0);
        let remaining_space = ship_inventory.remaining_space_for(
            &ship.behavior.harvested_gas,
            &broker.inventories().item_manifest,
        );

        ship.behavior
            .state
            .flip_task_depending_on_inventory(used_space, remaining_space);

        match ship.behavior.state {
            AutoMineState::Mining => {
                let (Ok((harvester, engine, owner)), Some(position)) = (
                    equipment.get(ship.entity),
                    broker.distances.position_of(ship.entity),
                ) else {
                    continue;
                };

                // Everyone else is probably using a similar ship, so that's also how long we'd have to wait for them.
                let seconds_to_fill_up =
                    remaining_space as f32 / harvester.amount_per_second as f32;
                let harvesting_cost = (seconds_to_fill_up * engine.max_speed) as u32;

                let gas = ship.behavior.harvested_gas;
                let harvesters = harvesters.get_or_insert_with(|| count_harvesters(&broker));
                let danger = found_danger.get_or_insert_with(|| danger.find());
                let Some(gas_giant) = find_gas_giant(
                    position,
                    gas,
                    harvesting_cost,
                    &all_gas_giants,
                    harvesters,
                    |sector| !danger.threatens(owner.faction_id, sector),
                    &mut broker.distances,
                ) else {
                    continue;
                };

                harvesters.add(gas_giant, 1);
                task_writer.write(InsertTaskIntoQueueCommand {
                    entity: ship.entity,
                    task: HarvestGas::new(gas_giant, gas).into(),
                    insertion_mode: TaskInsertionMode::Append,
                });
            }
            AutoMineState::Trading => {
                let market = market.get_or_insert_with(|| broker.create_market());
                let is_selling = broker.sell_cargo(market, ship.entity);
                if !is_selling && !is_carrying_gas {
                    // Nobody wants the rest of our cargo right now, but that's no reason to stop working.
                    ship.behavior.state = AutoMineState::Mining;
                }
            }
        }
    }
}

/// How many ships are harvesting each of the gas giants, or on their way to do so.
#[must_use]
fn count_harvesters(broker: &Broker) -> Assignments {
    Assignments::from_tasks(broker.task_queues(), |_, task| match task {
        TaskKind::HarvestGas { data } => Some((data.target.into(), 1)),
        _ => None,
    })
}

/// Close gas giants are preferred, but only a few ships are able to harvest them at the same time.
/// Everyone else has to wait for them to finish, which might take longer than going somewhere else.
///
/// `harvesting_cost` is the distance a ship could have travelled in the time it takes to fill up its inventory.
#[must_use]
#[allow(clippy::too_many_arguments)]
fn find_gas_giant(
    position: SectorPosition,
    gas: ItemId,
    harvesting_cost: u32,
    all_gas_giants: &Query<(Entity, &Celestial, &GasGiant, &InteractionQueue)>,
    harvesters: &Assignments,
    is_safe: impl Fn(SectorEntity) -> bool,
    distances: &mut Distances,
) -> Option<CelestialEntity> {
    all_gas_giants
        .iter()
        .filter(|(_, _, gas_giant, _)| gas_giant.resources.contains(&gas))
        .filter_map(|(entity, celestial, _, queue)| {
            let gas_giant_position = distances.position_of(entity)?;
            if !is_safe(gas_giant_position.sector) {
                return None;
            }
            let distance = distances.between(position, gas_giant_position)?;
            let rounds_to_wait = harvesters.get(entity) / queue.maximum_interactions();
            let cost = distance.saturating_add(rounds_to_wait.saturating_mul(harvesting_cost));
            Some(((cost, celestial.id), entity))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, entity)| entity.into())
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, Vec2};
    use common::components::celestials::Celestial;
    use common::components::ship_behavior::ShipBehavior;
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::constants::SIMULTANEOUS_PLANET_INTERACTIONS;
    use common::session_data::ship_configs::MOCK_HARVESTING_SHIP_CONFIG_ID;
    use common::simulation_time::SimulationTimestamp;
    use common::types::auto_mine_state::AutoMineState;
    use common::types::ship_behaviors::AutoHarvestBehavior;
    use game_data::{HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID, ItemId, SILICA_ITEM_ID};
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    /// The amount of ships which are able to harvest the same gas giant at once.
    const CAPACITY: usize = SIMULTANEOUS_PLANET_INTERACTIONS as usize;
    const CLOSE: (Hex, f32, ItemId) = (LEFT_SECTOR, 100.0, HYDROGEN);
    const FAR_AWAY: (Hex, f32, ItemId) = (LEFT_SECTOR, -400.0, HYDROGEN);
    const OTHER_SECTOR: (Hex, f32, ItemId) = (RIGHT_SECTOR, 0.0, HYDROGEN);

    /// Gas giants are described by their sector, their position and what's in there.
    /// All ships start in the center of the left sector, and need a few seconds to fill up their inventory.
    fn create_app<const SHIPS: usize>(gas_giants: &[(Hex, f32, ItemId)]) -> (App, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        for sector in [LEFT_SECTOR, RIGHT_SECTOR] {
            let builder = universe.sectors.add(sector);
            for (_, y, gas) in gas_giants.iter().filter(|x| x.0 == sector) {
                let kind = CelestialKindSaveData::GasGiant {
                    resources: vec![*gas],
                };
                builder.with_celestial(SectorCelestialBuilder::new(kind, Vec2::new(0.0, *y)));
            }
        }
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));

        add_ships(&mut universe, MOCK_HARVESTING_SHIP_CONFIG_ID, SHIPS);
        for ship in &mut universe.ships.data {
            ship.position.local_position = Vec2::ZERO;
        }

        let mut app = universe.build();
        let ships = find_ships(&mut app);
        for ship in ships {
            set_storage_space(&mut app, ship, HYDROGEN, 100);
        }
        (app, ships)
    }

    fn start_harvesting(app: &mut App, ships: &[Entity]) {
        start(app, ships, AutoMineState::Mining);
    }

    fn start(app: &mut App, ships: &[Entity], state: AutoMineState) {
        for ship in ships {
            let behavior = AutoHarvestBehavior {
                harvested_gas: HYDROGEN,
                state,
            };
            app.world_mut()
                .entity_mut(*ship)
                .insert(ShipBehavior::new(behavior, SimulationTimestamp::MIN));
        }
        app.update();
    }

    /// The amount of harvesters for each of the gas giants.
    fn harvesters<const GAS_GIANTS: usize>(app: &mut App) -> [usize; GAS_GIANTS] {
        let world = app.world_mut();
        let mut gas_giants: Vec<_> = world
            .query::<(Entity, &Celestial)>()
            .iter(world)
            .map(|(entity, x)| (x.id, entity))
            .collect();
        gas_giants.sort();

        let targets: Vec<Entity> = world
            .query::<&TaskQueue>()
            .iter(world)
            .flat_map(|x| x.kinds())
            .filter_map(|x| match x {
                TaskKind::HarvestGas { data } => Some(data.target.into()),
                _ => None,
            })
            .collect();
        std::array::from_fn(|i| targets.iter().filter(|x| **x == gas_giants[i].1).count())
    }

    #[test]
    fn harvesters_prefer_the_closest_gas_giant() {
        let (mut app, ships) = create_app::<CAPACITY>(&[FAR_AWAY, CLOSE]);
        start_harvesting(&mut app, &ships);
        assert_eq!([0, CAPACITY], harvesters(&mut app));
    }

    #[test]
    fn harvesters_look_for_another_gas_giant_before_they_wait_in_line() {
        let (mut app, ships) = create_app::<{ 2 * CAPACITY }>(&[FAR_AWAY, CLOSE]);
        start_harvesting(&mut app, &ships);
        assert_eq!([CAPACITY, CAPACITY], harvesters(&mut app));
    }

    #[test]
    fn harvesters_wait_in_line_if_everything_is_occupied() {
        let (mut app, ships) = create_app::<{ 2 * CAPACITY + 1 }>(&[FAR_AWAY, CLOSE]);
        start_harvesting(&mut app, &ships);
        assert_eq!([CAPACITY, CAPACITY + 1], harvesters(&mut app));
    }

    #[test]
    fn harvesters_that_are_already_on_their_way_are_taken_into_account() {
        let (mut app, ships) = create_app::<{ CAPACITY + 1 }>(&[FAR_AWAY, CLOSE]);
        start_harvesting(&mut app, &ships[1..]);
        assert_eq!([0, CAPACITY], harvesters(&mut app));
        start_harvesting(&mut app, &ships[..1]);
        assert_eq!([1, CAPACITY], harvesters(&mut app));
    }

    #[test]
    fn harvesters_go_to_other_sectors_if_there_is_nothing_in_their_own_one() {
        let (mut app, ships) = create_app::<1>(&[OTHER_SECTOR]);
        start_harvesting(&mut app, &ships);
        assert_eq!([1], harvesters(&mut app));
    }

    #[test]
    fn gas_giants_without_the_right_gas_are_ignored() {
        let wrong_gas = (LEFT_SECTOR, 100.0, IRON_ORE_ITEM_ID);
        let (mut app, ships) = create_app::<1>(&[wrong_gas, OTHER_SECTOR]);
        start_harvesting(&mut app, &ships);
        assert_eq!([0, 1], harvesters(&mut app));
    }

    #[test]
    fn harvesters_wait_until_somebody_wants_their_gas() {
        let (mut app, [ship]) = create_app(&[CLOSE]);
        give(&mut app, ship, HYDROGEN, 1);
        start(&mut app, &[ship], AutoMineState::Trading);
        run_ticks(&mut app, 100);
        assert!(is_idle(&app, ship));
    }

    /// They might have been traders before.
    #[test]
    fn cargo_that_nobody_wants_does_not_stop_ships_from_harvesting() {
        let (mut app, [ship]) = create_app(&[CLOSE]);
        give(&mut app, ship, SILICA_ITEM_ID, 1);
        start(&mut app, &[ship], AutoMineState::Trading);
        run_ticks(&mut app, 100);
        assert_eq!([1], harvesters(&mut app));
        assert_eq!(1, stored(&app, ship, SILICA_ITEM_ID));
    }
}
