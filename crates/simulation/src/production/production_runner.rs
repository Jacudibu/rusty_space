use bevy::log::error;
use bevy::prelude::{Commands, MessageWriter, Mut, Or, Query, Res, ResMut, With};

use crate::production::production_kind::ProductionKind;
use crate::production::state::{GlobalProductionState, SingleProductionState};
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::Shipyard;
use common::components::{InSector, Owner, Sector, Station};
use common::events::InventoryUpdateForProductionMessage;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime, SimulationTimestamp};
use common::simulation_transform::SimulationTransform;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId,
};
use entity_spawners::spawn_ship::spawn_ship;
use game_data::ShipyardModuleId;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn check_if_production_is_finished_and_start_new_one(
    mut commands: Commands,
    sector_query: Query<&Sector>,
    mut ship_id_map: ResMut<ShipIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    simulation_time: Res<SimulationTime>,
    mut global_production_state: ResMut<GlobalProductionState>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut inventory_update_writer: MessageWriter<InventoryUpdateForProductionMessage>,
    mut producer_query: Query<
        (
            &Station,
            Option<&mut Shipyard>,
            &SimulationTransform,
            &InSector<Station>,
            &Owner,
        ),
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
        let Ok((_, shipyard, transform, in_sector, owner)) = producer_query.get_mut(next.entity)
        else {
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
                &sector_query,
                &mut ship_id_map,
                &mut next_ids,
                &ship_configs,
                now,
                &next,
                shipyard,
                transform,
                in_sector,
                &module_id,
                owner.faction_id,
            ),
        }

        inventory_update_writer.write(InventoryUpdateForProductionMessage::new(next.entity));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn process_finished_ship_production(
    commands: &mut Commands,
    sector_query: &Query<&Sector>,
    ship_id_map: &mut ResMut<ShipIdMap>,
    next_ids: &mut NextPersistentIds,
    ship_configs: &ShipConfigurationManifest,
    now: CurrentSimulationTimestamp,
    next: &SingleProductionState,
    shipyard: Option<Mut<Shipyard>>,
    transform: &SimulationTransform,
    in_sector: &InSector<Station>,
    module_id: &ShipyardModuleId,
    owner: PersistentFactionId,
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

    let Some(position) = module
        .active
        .iter()
        .position(|x| now.has_passed(x.finished_at))
    else {
        error!("There's no finished ship at shipyard {}!", next.entity);
        return;
    };
    let order = module.active.remove(position);

    let Some(ship_configuration) = ship_configs.get_by_id(&order.ship_config) else {
        error!("Unable to spawn unknown ship {:?}!", order.ship_config);
        return;
    };

    let Ok(sector) = sector_query.get(in_sector.sector().into()) else {
        error!("Shipyard {} is not inside a valid sector!", next.entity);
        return;
    };
    let local_position = transform.translation - sector.world_pos;

    spawn_ship(
        commands,
        next_ids.ship(),
        ship_configuration.name.clone(),
        sector_query,
        in_sector.sector(),
        local_position,
        0.0,
        ShipVelocity::default(),
        BehaviorBuilder::AutoTrade,
        SimulationTimestamp::MIN,
        ship_id_map,
        ship_configuration,
        owner,
    );
}
