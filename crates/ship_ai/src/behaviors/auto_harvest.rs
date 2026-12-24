use crate::behaviors::auto_mine;
use crate::utility::broker::Broker;
use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{MessageWriter, Query};
use common::components::celestials::{Celestial, GasGiant};
use common::components::{InSector, Sector, SectorWithCelestials};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::simulation_transform::SimulationTransform;
use common::types::auto_mine_state;
use common::types::entity_wrappers::SectorEntity;
use common::types::ship_behaviors::AutoHarvestBehavior;
use common::types::ship_tasks::{HarvestGas, MoveToSector};
use game_data::ItemId;

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    mut ships: IdleShips<AutoHarvestBehavior>,
    all_sectors_with_gas_giants: Query<&SectorWithCelestials>,
    all_sectors: Query<&Sector>,
    all_gas_giants: Query<(&Celestial, &GasGiant)>,
    all_transforms: Query<&SimulationTransform>,
    mut broker: Broker,
    mut harvest_gas_event_writer: MessageWriter<InsertTaskIntoQueueCommand<HarvestGas>>,
    mut move_to_sector_event_writer: MessageWriter<InsertTaskIntoQueueCommand<MoveToSector>>,
) {
    let mut market = None;

    for mut ship in ships.take_due() {
        let ship_inventory = broker.inventories.inventories.get(ship.entity).unwrap();
        let used_space = ship_inventory.total_used_space();
        let remaining_space = ship_inventory.remaining_space_for(
            &ship.behavior.harvested_gas,
            &broker.inventories.item_manifest,
        );

        ship.behavior
            .state
            .flip_task_depending_on_inventory(used_space, remaining_space);

        match ship.behavior.state {
            auto_mine_state::AutoMineState::Mining => {
                if let Ok(sector_planets) =
                    all_sectors_with_gas_giants.get(ship.in_sector.sector.into())
                {
                    let ship_pos = all_transforms.get(ship.entity).unwrap().translation;

                    if let Some((closest_planet, _)) = sector_planets
                        .gas_giants
                        .iter()
                        .filter_map(|planet| {
                            Some((planet, all_gas_giants.get(planet.into()).ok()?))
                        })
                        .filter(|(_, (_, x))| x.resources.contains(&ship.behavior.harvested_gas))
                        .min_by_key(|(planet, (celestial, _))| {
                            let distance = auto_mine::entity_distance_to_ship_squared(
                                &all_transforms,
                                ship_pos,
                                *planet,
                            );
                            (distance, celestial.id)
                        })
                    {
                        harvest_gas_event_writer.write(InsertTaskIntoQueueCommand {
                            entity: ship.entity,
                            insertion_mode: TaskInsertionMode::Append,
                            task_data: HarvestGas::new(
                                *closest_planet,
                                ship.behavior.harvested_gas,
                            ),
                        });
                        continue;
                    }
                }

                // No planets available in current sector, go somewhere else!
                let Some(target_sector) = find_nearby_sector_with_gas_giants(
                    &all_gas_giants,
                    &all_sectors_with_gas_giants,
                    &all_sectors,
                    ship.in_sector,
                    &ship.behavior.harvested_gas,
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
            auto_mine_state::AutoMineState::Trading => {
                let market = market.get_or_insert_with(|| broker.create_market());
                broker.sell_cargo(market, ship.entity);
            }
        }
    }
}

#[must_use]
fn find_nearby_sector_with_gas_giants(
    all_gas_giants: &Query<(&Celestial, &GasGiant)>,
    all_sectors_with_celestials: &Query<&SectorWithCelestials>,
    all_sectors: &Query<&Sector>,
    in_sector: &InSector,
    gas: &ItemId,
) -> Option<SectorEntity> {
    let nearby_sectors_with_asteroids =
        pathfinding::surrounding_sector_search::surrounding_sector_search(
            all_sectors,
            in_sector.sector,
            1,
            u8::MAX, // TODO: Should be limited
            all_sectors_with_celestials,
            |sector_with_celestials| {
                sector_with_celestials.gas_giants.iter().any(|x| {
                    all_gas_giants
                        .get(x.into())
                        .is_ok_and(|(_, x)| x.resources.contains(gas))
                })
            },
        );

    nearby_sectors_with_asteroids.first().map(|x| x.sector)
}
