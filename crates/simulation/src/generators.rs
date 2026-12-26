//! Generators use up energy cells, and determine who owns their sector.

use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, MessageWriter, Query, Res,
    With,
};
use common::commands::SupplyGeneratorCommand;
use common::components::shipyard::Shipyard;
use common::components::{Generator, InSector, Owner, SectorContents, Station};
use common::energy_demand::EnergyDemand;
use common::events::{
    GeneratorWasSuppliedEvent, InventoryForProductionChangedEvent, StationModulesChangedEvent,
};
use common::simulation_time::SimulationTime;
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::SectorEntity;
use economy::{BuyOrders, Inventory, TradeOrder};
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest};
use std::collections::BTreeSet;

pub struct GeneratorPlugin;
impl Plugin for GeneratorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<GeneratorWasSuppliedEvent>()
            .add_message::<SupplyGeneratorCommand>()
            .add_message::<StationModulesChangedEvent>()
            .add_message::<InventoryForProductionChangedEvent>()
            .add_systems(
                FixedUpdate,
                (
                    change_suppliers,
                    update_storage,
                    claim_sectors,
                    consume_energy_cells,
                )
                    .chain()
                    .in_set(GeneratorSystems)
                    .in_set(SimulationSystems::Production),
            );
    }
}

/// Decides who owns which sector. Part of [SimulationSystems::Production], and needs to be done before stations start
/// to work on anything.
#[derive(bevy::prelude::SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GeneratorSystems;

fn change_suppliers(
    mut messages: MessageReader<SupplyGeneratorCommand>,
    mut generators: Query<(&mut Generator, Option<&Owner>)>,
) {
    for message in messages.read() {
        let Ok((mut generator, owner)) = generators.get_mut(message.generator.into()) else {
            continue;
        };
        if owner.is_some_and(|x| x.faction_id != message.faction) {
            continue;
        }
        if message.is_enabled {
            generator.suppliers.insert(message.faction);
        } else {
            generator.suppliers.remove(&message.faction);
        }
    }
}

/// Every new module makes the generator of its sector need more energy cells.
fn update_storage(
    mut changed_stations: MessageReader<StationModulesChangedEvent>,
    stations: Query<&InSector<Station>>,
    sectors: Query<&SectorContents<Generator>>,
    mut generators: Query<(&mut Inventory, &mut BuyOrders), With<Generator>>,
    demand: EnergyDemand,
) {
    for message in changed_stations.read() {
        let Ok(sector) = stations.get(message.station.into()).map(|x| x.sector()) else {
            continue;
        };
        for generator in sectors.get(sector.into()).iter().flat_map(|x| x.iter()) {
            if let Ok((mut inventory, mut buy_orders)) = generators.get_mut(generator.into()) {
                demand.update_storage(sector, &mut inventory, &mut buy_orders);
            }
        }
    }
}

/// Whoever delivers energy cells to a dormant generator owns the sector from now on, including all the stations inside.
fn claim_sectors(
    mut commands: Commands,
    mut events: MessageReader<GeneratorWasSuppliedEvent>,
    simulation_time: Res<SimulationTime>,
    mut generators: Query<(&mut Generator, &InSector<Generator>, Option<&Owner>)>,
    stations_in_sectors: Query<&SectorContents<Station>>,
    mut stations: Query<(&Station, &Owner, Option<&mut Shipyard>)>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let mut already_claimed = EntityHashSet::default();
    for event in events.read() {
        let Ok((mut generator, sector, owner)) = generators.get_mut(event.generator.into()) else {
            continue;
        };
        if owner.is_some() || !already_claimed.insert(event.generator.into()) {
            continue;
        }

        // The first energy cell is used up right away
        generator.cell_lasts_until = simulation_time.now().into();
        // Everybody else has lost the race
        generator.suppliers = BTreeSet::from([event.faction]);

        let sector = Entity::from(sector.sector());
        for entity in [sector, event.generator.into()] {
            let faction_id = event.faction;
            commands.entity(entity).insert(Owner { faction_id });
        }

        let mut stations_in_sector: Vec<_> = stations_in_sectors
            .get(sector)
            .iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| Some((stations.get(x.into()).ok()?.0.id, Entity::from(x))))
            .collect();
        stations_in_sector.sort_unstable();
        for (_, entity) in stations_in_sector {
            let Ok((_, owner, shipyard)) = stations.get_mut(entity) else {
                continue;
            };
            if owner.faction_id != event.faction {
                let faction_id = event.faction;
                commands.entity(entity).insert(Owner { faction_id });
                if let Some(mut shipyard) = shipyard {
                    // Nobody else gets to use the ship templates of the previous owner
                    shipyard.queue.clear();
                }
            }
            // Everything has been waiting for this
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
        }
    }
}

/// As soon as a generator would need another energy cell but doesn't have any left, its sector becomes neutral.
#[allow(clippy::type_complexity)]
fn consume_energy_cells(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    demand: EnergyDemand,
    mut generators: Query<
        (
            Entity,
            &mut Generator,
            &InSector<Generator>,
            &mut Inventory,
            &mut BuyOrders,
        ),
        With<Owner>,
    >,
) {
    let now = simulation_time.now();
    for (entity, mut generator, sector, mut inventory, mut buy_orders) in &mut generators {
        if now.has_not_passed(generator.cell_lasts_until) {
            continue;
        }

        let sector: SectorEntity = sector.sector();
        let duration = demand.duration_per_cell(sector);
        while now.has_passed(generator.cell_lasts_until) {
            if inventory.available_right_now(&ENERGY_CELL_ITEM_ID) == 0 {
                for entity in [entity, sector.into()] {
                    commands.entity(entity).remove::<Owner>();
                }
                break;
            }
            inventory.remove_item(ENERGY_CELL_ITEM_ID, 1, &items);
            generator.cell_lasts_until.add_milliseconds(duration);
        }
        buy_orders.update(&inventory, &items);
    }
}
