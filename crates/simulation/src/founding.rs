//! Whoever wants to settle on a planet has to get it done, otherwise somebody else gets a chance.

use bevy::prelude::{Commands, Entity, Query, Res, ResMut, With, error};
use common::components::{ConstructionSite, ConstructionSiteStatus, FoundingDeadline, Station};
use common::constants::COLONY_FOUNDING_TIMEOUT;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use economy::{BuyOrders, Inventory};
use entity_spawners::spawn_station::count_missing_items;

/// Building something starts the deadline all over again, and nothing else does. That way, it's not possible to reserve a
/// planet forever by delivering a tiny bit every now and then, or nothing at all.
pub(crate) fn update_founding_deadlines(
    time: Res<SimulationTime>,
    mut sites: Query<(
        &ConstructionSite,
        &Inventory,
        &BuyOrders,
        &mut FoundingDeadline,
    )>,
) {
    let next_deadline = time.now().add_milliseconds(COLONY_FOUNDING_TIMEOUT);
    for (site, inventory, buy_orders, mut deadline) in &mut sites {
        deadline.missing_items = count_missing_items(buy_orders, inventory);
        let was_built = matches!(site.status, ConstructionSiteStatus::Ok);
        if was_built || deadline.construction.is_none() {
            deadline.construction = Some(next_deadline);
        }
    }
}

/// The planet is free again afterwards, and all the materials are lost. Ships notice on their own that there's nothing left.
pub(crate) fn abandon_colonies(
    mut commands: Commands,
    time: Res<SimulationTime>,
    sites: Query<(Entity, &ConstructionSite, &FoundingDeadline)>,
    stations: Query<(), With<Station>>,
    mut construction_site_ids: ResMut<ConstructionSiteIdMap>,
    mut station_ids: ResMut<StationIdMap>,
) {
    for (entity, site, deadline) in &sites {
        if !deadline.has_passed(time.now()) {
            continue;
        }
        construction_site_ids.remove_by_entity(&entity.into());
        commands.entity(entity).despawn();

        if stations.contains(site.station.into()) {
            station_ids.remove_by_entity(&site.station);
            commands.entity(site.station.into()).despawn();
        } else {
            error!("Construction Site {entity:?} lost its colony!");
        }
    }
}
