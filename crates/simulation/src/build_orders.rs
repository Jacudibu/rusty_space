use crate::construction_sites::remove_construction_site;
use bevy::prelude::{
    Commands, MessageReader, MessageWriter, Name, Query, Res, ResMut, Without, error,
};
use common::commands::{BuildOrderChange, ChangeBuildOrderCommand};
use common::components::{ConstructionSite, SectorWithCelestials, Station};
use common::events::InventoryForProductionChangedEvent;
use common::types::entity_id_map::ConstructionSiteIdMap;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, TradeOrder};
use entity_spawners::spawn_station::{
    ConstructionSiteSpawnData, create_buy_orders_for_remaining_materials, spawn_construction_site,
};
use game_data::{ConstructableModules, ItemManifest};

/// Applies all requested changes to construction sites, which are created and removed as necessary.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn change_build_orders(
    mut commands: Commands,
    mut messages: MessageReader<ChangeBuildOrderCommand>,
    mut stations: Query<
        (&mut Station, &mut Inventory, &Name, &SectorPosition),
        Without<ConstructionSite>,
    >,
    mut construction_sites: Query<
        (&mut ConstructionSite, &mut BuyOrders, &Inventory),
        Without<Station>,
    >,
    sectors_with_celestials: Query<&SectorWithCelestials>,
    mut construction_site_id_map: ResMut<ConstructionSiteIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
    modules: ConstructableModules,
    items: Res<ItemManifest>,
) {
    for (station_entity, changes) in group_by_station(messages.read()) {
        let Ok((mut station, mut station_inventory, name, position)) =
            stations.get_mut(station_entity.into())
        else {
            error!("Unable to change the build order of {station_entity:?}, it's not a station!");
            continue;
        };

        let Some(site_entity) = station.construction_site else {
            let mut build_order = Vec::new();
            for change in changes {
                change.apply(&mut build_order, 0);
            }
            if build_order.is_empty() {
                continue;
            }

            let celestials = sectors_with_celestials.get(position.sector.into()).ok();
            station.construction_site = Some(spawn_construction_site(
                &mut commands,
                &mut construction_site_id_map,
                name,
                *position,
                station_entity,
                celestials.map(|x| &x.center_mass),
                ConstructionSiteSpawnData::new(
                    next_ids.construction_site(),
                    build_order,
                    0.0,
                    &modules,
                    &items,
                ),
            ));
            continue;
        };

        let Ok((mut site, mut buy_orders, site_inventory)) =
            construction_sites.get_mut(site_entity.into())
        else {
            error!("Construction site {site_entity:?} is gone!");
            continue;
        };

        let modules_in_progress = site.modules_in_progress();
        for change in changes {
            change.apply(&mut site.build_order, modules_in_progress);
        }

        if site.build_order.is_empty() {
            station.construction_site = None;
            remove_construction_site(
                &mut commands,
                &mut construction_site_id_map,
                site_entity,
                site_inventory,
                &mut station_inventory,
                &items,
            );
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(
                station_entity.into(),
            ));
        } else {
            *buy_orders = create_buy_orders_for_remaining_materials(
                &site.build_order,
                site.next_construction_step,
                &modules,
                &items,
            );
            buy_orders.update(site_inventory, &items);
        }
    }
}

/// New construction sites only exist after all commands have been applied, so everything that belongs together needs to be processed at once.
fn group_by_station<'a>(
    messages: impl Iterator<Item = &'a ChangeBuildOrderCommand>,
) -> Vec<(StationEntity, Vec<BuildOrderChange>)> {
    let mut result: Vec<(StationEntity, Vec<BuildOrderChange>)> = Vec::new();
    for message in messages {
        match result
            .iter_mut()
            .find(|(station, _)| *station == message.station)
        {
            Some((_, changes)) => changes.push(message.change),
            None => result.push((message.station, vec![message.change])),
        }
    }
    result
}
