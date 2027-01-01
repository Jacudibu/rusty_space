use bevy::log::error;
use bevy::prelude::{Commands, MessageWriter, Mut, Or, Query, Res, ResMut, With};

use crate::production::production_kind::ProductionKind;
use crate::production::state::{GlobalProductionState, SingleProductionState};
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::Shipyard;
use common::components::{Owner, Station};
use common::events::{InventoryForProductionChangedEvent, ShipWasBuiltEvent};
use common::session_data::{Fleets, ShipConfigurationManifest};
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime, SimulationTimestamp};
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId,
};
use common::types::sector_position::SectorPosition;
use entity_spawners::spawn_ship::{create_inventory, spawn_ship};
use game_data::{AMMUNITION_ITEM_ID, ItemManifest, ShipyardModuleId};

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn check_if_production_is_finished_and_start_new_one(
    mut commands: Commands,
    mut ship_id_map: ResMut<ShipIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    simulation_time: Res<SimulationTime>,
    mut global_production_state: ResMut<GlobalProductionState>,
    ship_configs: Res<ShipConfigurationManifest>,
    items: Res<ItemManifest>,
    fleets: Res<Fleets>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
    mut ship_was_built_writer: MessageWriter<ShipWasBuiltEvent>,
    mut producer_query: Query<
        (&Station, Option<&mut Shipyard>, &SectorPosition, &Owner),
        Or<(With<ProductionFacility>, With<Shipyard>)>,
    >,
) {
    let now = simulation_time.now();

    // New ships receive their ids in this order, so it has to be the same one on every machine
    let mut finished: Vec<_> =
        std::iter::from_fn(|| global_production_state.pop_finished(now)).collect();
    finished.sort_by_cached_key(|x| {
        let station = producer_query.get(x.entity).ok().map(|x| x.0.id());
        (x.finished_at, station, x.kind)
    });

    for next in finished {
        let Ok((_, shipyard, position, owner)) = producer_query.get_mut(next.entity) else {
            error!(
                "Was unable to find producer {} for scheduled production completion!",
                next.entity
            );
            continue;
        };

        match next.kind {
            ProductionKind::Item(_) => {
                // The yields are added in response to the message below, as soon as there's enough storage space.
            }
            ProductionKind::Shipyard(module_id) => process_finished_ship_production(
                &mut commands,
                &mut ship_id_map,
                &mut next_ids,
                &ship_configs,
                &items,
                &fleets,
                now,
                &next,
                shipyard,
                *position,
                &module_id,
                owner.faction_id,
                &mut ship_was_built_writer,
            ),
        }

        inventory_update_writer.write(InventoryForProductionChangedEvent::new(next.entity));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn process_finished_ship_production(
    commands: &mut Commands,
    ship_id_map: &mut ResMut<ShipIdMap>,
    next_ids: &mut NextPersistentIds,
    ship_configs: &ShipConfigurationManifest,
    items: &ItemManifest,
    fleets: &Fleets,
    now: CurrentSimulationTimestamp,
    next: &SingleProductionState,
    shipyard: Option<Mut<Shipyard>>,
    position: SectorPosition,
    module_id: &ShipyardModuleId,
    owner: PersistentFactionId,
    ship_was_built_writer: &mut MessageWriter<ShipWasBuiltEvent>,
) {
    let Some(mut shipyard) = shipyard else {
        error!(
            "Was unable to find Shipyard for entity {} to trigger ship completion!",
            next.entity
        );
        return;
    };

    let Some(module) = shipyard.modules.get_mut(module_id) else {
        error!(
            "Was unable to trigger shipyard construction finish for entity {} and module id {:?}! Guess it was destroyed?",
            next.entity, module_id
        );
        return;
    };

    let Some(index) = module
        .active
        .iter()
        .position(|x| now.has_passed(x.finished_at))
    else {
        error!("There's no finished ship at shipyard {}!", next.entity);
        return;
    };
    let order = module.active.remove(index);

    let Some(ship_configuration) = ship_configs.get_by_id(&order.ship_config) else {
        error!("Unable to spawn unknown ship {:?}!", order.ship_config);
        return;
    };

    let mut inventory = create_inventory(ship_configuration);
    let ammunition = ship_configuration.design.ammunition;
    if ammunition > 0 {
        inventory.add_item(AMMUNITION_ITEM_ID, ammunition, items);
    }

    // Whoever has requested this ship might be gone, or behind enemy lines
    let behavior = order.fleet.map(|id| {
        let fleet = fleets.get(id).filter(|x| x.owner == owner);
        match fleet.is_some_and(|x| x.supplies.is_requesting_ships) {
            true => BehaviorBuilder::Fleet {
                fleet: id,
                is_with_fleet: false,
                is_replacement: true,
            },
            false => BehaviorBuilder::FleetReserve,
        }
    });
    let is_on_its_own = behavior.is_none();

    let ship = spawn_ship(
        commands,
        next_ids.ship(),
        ship_configuration.design.name.clone(),
        position,
        0.0,
        ShipVelocity::default(),
        // The ship AI is going to find something better
        behavior.unwrap_or(BehaviorBuilder::HoldPosition),
        SimulationTimestamp::MIN,
        ship_id_map,
        ship_configuration,
        inventory,
        owner,
    );
    if is_on_its_own {
        ship_was_built_writer.write(ShipWasBuiltEvent { ship });
    }
}
