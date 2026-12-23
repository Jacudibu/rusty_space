use bevy::log::error;
use bevy::prelude::{Commands, MessageWriter, Mut, Or, Query, Res, ResMut, With};

use crate::production::production_kind::ProductionKind;
use crate::production::state::{GlobalProductionState, SingleProductionState};
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::Shipyard;
use common::components::{InSector, Owner, Sector};
use common::events::InventoryUpdateForProductionMessage;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime, SimulationTimestamp};
use common::simulation_transform::SimulationTransform;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
use entity_spawners::spawn_ship::spawn_ship;
use game_data::ShipyardModuleId;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn check_if_production_is_finished_and_start_new_one(
    mut commands: Commands,
    mut sector_query: Query<&mut Sector>,
    mut ship_id_map: ResMut<ShipIdMap>,
    simulation_time: Res<SimulationTime>,
    mut global_production_state: ResMut<GlobalProductionState>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut inventory_update_writer: MessageWriter<InventoryUpdateForProductionMessage>,
    mut producer_query: Query<
        (
            Option<&mut Shipyard>,
            &SimulationTransform,
            &InSector,
            &Owner,
        ),
        Or<(With<ProductionFacility>, With<Shipyard>)>,
    >,
) {
    let now = simulation_time.now();
    while let Some(next) = global_production_state.peek() {
        if now.has_not_passed(next.finished_at) {
            break;
        }

        let next = global_production_state.pop().unwrap();

        let Ok((shipyard, transform, in_sector, owner)) = producer_query.get_mut(next.entity)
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
                &mut sector_query,
                &mut ship_id_map,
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
    sector_query: &mut Query<&mut Sector>,
    ship_id_map: &mut ResMut<ShipIdMap>,
    ship_configs: &ShipConfigurationManifest,
    now: CurrentSimulationTimestamp,
    next: &SingleProductionState,
    shipyard: Option<Mut<Shipyard>>,
    transform: &SimulationTransform,
    in_sector: &InSector,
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

    let Ok(sector) = sector_query.get(in_sector.get().into()) else {
        error!("Shipyard {} is not inside a valid sector!", next.entity);
        return;
    };
    let local_position = transform.translation - sector.world_pos;

    spawn_ship(
        commands,
        PersistentShipId::next(),
        ship_configuration.name.clone(),
        sector_query,
        in_sector.get(),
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
