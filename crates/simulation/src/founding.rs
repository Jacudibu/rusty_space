//! Whoever wants to settle on a planet has to get it done, otherwise somebody else gets a chance.

use bevy::prelude::{Commands, Entity, Query, Res, ResMut, With, error};
use common::components::{ConstructionSite, ConstructionSiteStatus, FoundingDeadlines, Station};
use common::constants::COLONY_FOUNDING_TIMEOUT;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use economy::{BuyOrders, Inventory};
use entity_spawners::spawn_station::count_missing_items;
use game_data::{ConstructableModules, ConstructableSiteData};

/// Every bit of progress starts the matching deadline all over again.
/// They only exist for as long as it's possible to do something about them.
pub(crate) fn update_founding_deadlines(
    time: Res<SimulationTime>,
    mut sites: Query<(
        &ConstructionSite,
        &Inventory,
        &BuyOrders,
        &mut FoundingDeadlines,
    )>,
    modules: ConstructableModules,
) {
    let next_deadline = time.now().add_milliseconds(COLONY_FOUNDING_TIMEOUT);
    let update =
        |deadline: &mut Option<SimulationTimestamp>, is_possible: bool, has_progress: bool| {
            *deadline = match is_possible {
                true => Some(deadline.filter(|_| !has_progress).unwrap_or(next_deadline)),
                false => None,
            }
        };

    for (site, inventory, buy_orders, mut deadlines) in &mut sites {
        // Using up some materials doesn't change this
        let missing_items = count_missing_items(buy_orders, inventory);
        let was_delivered = missing_items < deadlines.missing_items;
        deadlines.missing_items = missing_items;
        update(&mut deadlines.delivery, missing_items > 0, was_delivered);

        let module = site.build_order.first();
        let can_continue = module
            .and_then(|x| modules.get(&x.module))
            .is_some_and(|x| has_enough_materials(site, inventory, x));
        let was_built = matches!(site.status, ConstructionSiteStatus::Ok);
        update(&mut deadlines.construction, can_continue, was_built);
    }
}

/// Whether construction ships would be able to do something right now.
fn has_enough_materials(
    site: &ConstructionSite,
    inventory: &Inventory,
    data: &ConstructableSiteData,
) -> bool {
    if site.current_build_progress < site.progress_until_next_step {
        return true;
    }
    let next_step = (data.required_materials_per_step).get(site.next_construction_step);
    let mut materials = next_step.into_iter().flatten();
    materials.all(|x| inventory.available_right_now(&x.item_id) >= x.amount)
}

/// The planet is free again afterwards, and all the materials are lost. Ships notice on their own that there's nothing left.
pub(crate) fn abandon_colonies(
    mut commands: Commands,
    time: Res<SimulationTime>,
    sites: Query<(Entity, &ConstructionSite, &FoundingDeadlines)>,
    stations: Query<(), With<Station>>,
    mut construction_site_ids: ResMut<ConstructionSiteIdMap>,
    mut station_ids: ResMut<StationIdMap>,
) {
    for (entity, site, deadlines) in &sites {
        if !deadlines.have_passed(time.now()) {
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
