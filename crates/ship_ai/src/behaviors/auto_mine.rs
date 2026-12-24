use crate::utility::broker::Broker;
use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{Entity, MessageWriter, Query, Res, Vec2};
use common::components::{InSector, Sector, SectorWithAsteroids};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::simulation_time::SimulationTime;
use common::simulation_transform::SimulationTransform;
use common::types::auto_mine_state::AutoMineState;
use common::types::entity_wrappers::SectorEntity;
use common::types::ship_behaviors::AutoMineBehavior;
use common::types::ship_tasks::{MineAsteroid, MoveToSector};
use game_data::ItemId;

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    simulation_time: Res<SimulationTime>,
    mut ships: IdleShips<AutoMineBehavior>,
    all_sectors_with_asteroids: Query<&SectorWithAsteroids>,
    all_sectors: Query<&Sector>,
    all_transforms: Query<&SimulationTransform>,
    mut broker: Broker,
    mut mine_asteroid_event_writer: MessageWriter<InsertTaskIntoQueueCommand<MineAsteroid>>,
    mut move_to_sector_event_writer: MessageWriter<InsertTaskIntoQueueCommand<MoveToSector>>,
) {
    let now = simulation_time.now();
    let mut market = None;

    // Avoids selecting an asteroid which is close to leaving the sector
    let max_asteroid_age = now.add_milliseconds(15000);

    for mut ship in ships.take_due() {
        let ship_inventory = broker.inventories.inventories.get(ship.entity).unwrap();
        let used_space = ship_inventory.total_used_space();
        let remaining_space = ship_inventory
            .remaining_space_for(&ship.behavior.mined_ore, &broker.inventories.item_manifest);

        ship.behavior
            .state
            .flip_task_depending_on_inventory(used_space, remaining_space);

        match ship.behavior.state {
            AutoMineState::Mining => {
                if let Ok(asteroid_component) =
                    all_sectors_with_asteroids.get(ship.in_sector.sector.into())
                {
                    let ship_pos = all_transforms.get(ship.entity).unwrap().translation;

                    // TODO: Also Test whether asteroid_data contains the requested asteroid type
                    //          all_asteroids needs to be split by the item in order for this to work efficiently
                    if let Some(closest_asteroid) = asteroid_component
                        .asteroids
                        .get(&ship.behavior.mined_ore)
                        .iter()
                        .flat_map(|x| x.iter())
                        .filter(|x| max_asteroid_age.has_not_passed(&x.timestamp))
                        .min_by_key(|&asteroid| {
                            entity_distance_to_ship_squared(&all_transforms, ship_pos, asteroid)
                        })
                    {
                        mine_asteroid_event_writer.write(InsertTaskIntoQueueCommand {
                            entity: ship.entity,
                            insertion_mode: TaskInsertionMode::Append,
                            task_data: MineAsteroid::new(closest_asteroid.entity),
                        });
                        continue;
                    }
                }

                // No asteroids available in current sector, go somewhere else!
                let Some(target_sector) = find_nearby_sector_with_asteroids(
                    &all_sectors_with_asteroids,
                    &all_sectors,
                    ship.in_sector,
                    &ship.behavior.mined_ore,
                ) else {
                    continue;
                };

                move_to_sector_event_writer.write(InsertTaskIntoQueueCommand {
                    entity: ship.entity,
                    insertion_mode: TaskInsertionMode::Append,
                    task_data: MoveToSector {
                        sector: target_sector,
                    },
                });
            }
            AutoMineState::Trading => {
                let market = market.get_or_insert_with(|| broker.create_market());
                broker.sell_cargo(market, ship.entity);
            }
        }
    }
}

#[must_use]
fn find_nearby_sector_with_asteroids(
    all_sectors_with_asteroids: &Query<&SectorWithAsteroids>,
    all_sectors: &Query<&Sector>,
    in_sector: &InSector,
    requested_material: &ItemId,
) -> Option<SectorEntity> {
    let nearby_sectors_with_asteroids =
        pathfinding::surrounding_sector_search::surrounding_sector_search(
            all_sectors,
            in_sector.sector,
            1,
            u8::MAX, // TODO: Should be limited
            all_sectors_with_asteroids,
            |x| x.asteroid_types().contains(requested_material),
        );

    let target_sector = nearby_sectors_with_asteroids.iter().min_by_key(|item| {
        let asteroid_data = all_sectors_with_asteroids.get(item.sector.into()).unwrap();

        let health = asteroid_data.remaining_percentage(requested_material);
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
