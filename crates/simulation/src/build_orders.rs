use crate::construction_sites::remove_construction_site;
use bevy::ecs::query::QueryData;
use bevy::prelude::{
    Commands, MessageReader, MessageWriter, Name, Query, Res, ResMut, Without, error,
};
use common::commands::{ChangeModulesCommand, TearDownModuleCommand};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{ConstantOrbit, ConstructionSite, Station, StationExtensions};
use common::events::InventoryForProductionChangedEvent;
use common::producers::ColonyClimate;
use common::types::entity_id_map::ConstructionSiteIdMap;
use common::types::entity_wrappers::StationEntity;
use common::types::module_counts::ModuleCounts;
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, TradeOrder};
use entity_spawners::spawn_station::{
    ConstructionSiteSpawnData, create_buy_orders_for_remaining_materials, spawn_construction_site,
};
use game_data::{BuildingCosts, ConstructableModuleId, ConstructableModules, ItemManifest};
use std::collections::BTreeMap;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct ExpandableStation {
    station: &'static mut Station,
    inventory: &'static mut Inventory,
    name: &'static Name,
    position: &'static SectorPosition,
    orbit: Option<&'static ConstantOrbit>,
    extensions: &'static StationExtensions,
    production: Option<&'static ProductionFacility>,
    shipyard: Option<&'static Shipyard>,
    climate: Option<&'static ColonyClimate>,
}

/// Applies all requested changes to construction sites, which are created and removed as necessary.
/// Whatever isn't needed until then is torn down within the same tick.
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_modules(
    mut commands: Commands,
    mut messages: MessageReader<ChangeModulesCommand>,
    mut stations: Query<ExpandableStation, Without<ConstructionSite>>,
    mut construction_sites: Query<
        (&mut ConstructionSite, &mut BuyOrders, &Inventory),
        Without<Station>,
    >,
    mut construction_site_id_map: ResMut<ConstructionSiteIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
    mut tear_down_writer: MessageWriter<TearDownModuleCommand>,
    modules: ConstructableModules,
    items: Res<ItemManifest>,
) {
    let kind_of = |module: &_| modules.kind(module);

    for (station_entity, changes) in group_by_station(messages.read()) {
        let Ok(mut station) = stations.get_mut(station_entity.into()) else {
            error!("Unable to change the modules of {station_entity:?}, it's not a station!");
            continue;
        };
        let mut construction_site = match station.station.construction_site {
            Some(entity) => match construction_sites.get_mut(entity.into()) {
                Ok(site) => Some((entity, site)),
                Err(_) => {
                    error!("Construction site {entity:?} is gone!");
                    continue;
                }
            },
            None => None,
        };

        let mut plan = ModulePlan::new(
            ModuleCounts::new(station.extensions, station.production, station.shipyard),
            construction_site.as_ref().map(|(_, (site, ..))| &**site),
        );
        for changes in changes {
            plan.apply(changes, &mut next_ids);
        }

        tear_down(
            &mut tear_down_writer,
            station_entity,
            plan.torn_down_right_away(kind_of),
        );
        let costs = station.climate.map(|x| BuildingCosts {
            climate: x.0,
            existing_buildings: plan.buildings(),
        });
        let build_order = plan.build_order().to_vec();
        let replaced_modules = plan.replaced(kind_of);

        match &mut construction_site {
            None if build_order.is_empty() => {}
            None => {
                let mut data = ConstructionSiteSpawnData::new(
                    next_ids.construction_site(),
                    None,
                    build_order,
                    costs,
                    &modules,
                    &items,
                );
                data.replaced_modules = replaced_modules;
                station.station.construction_site = Some(spawn_construction_site(
                    &mut commands,
                    &mut construction_site_id_map,
                    station.name,
                    *station.position,
                    station_entity,
                    station.orbit.copied(),
                    data,
                ));
            }
            Some((entity, (site, _, site_inventory)))
                if build_order.is_empty() && site.repairs.is_none() =>
            {
                station.station.construction_site = None;
                remove_construction_site(
                    &mut commands,
                    &mut construction_site_id_map,
                    *entity,
                    site_inventory,
                    &mut station.inventory,
                    &items,
                );
                inventory_update_writer.write(InventoryForProductionChangedEvent::new(
                    station_entity.into(),
                ));
            }
            Some((_, (site, buy_orders, site_inventory))) => {
                site.build_order = build_order;
                site.replaced_modules = replaced_modules;
                **buy_orders = create_buy_orders_for_remaining_materials(
                    site.repairs.as_ref(),
                    &site.build_order,
                    site.costs,
                    &modules,
                    &items,
                );
                buy_orders.update(site_inventory, &items);
            }
        }
    }
}

pub(crate) fn tear_down(
    writer: &mut MessageWriter<TearDownModuleCommand>,
    station: StationEntity,
    modules: BTreeMap<ConstructableModuleId, u32>,
) {
    for (module, amount) in modules {
        for _ in 0..amount {
            writer.write(TearDownModuleCommand { station, module });
        }
    }
}

/// New construction sites only exist after all commands have been applied, so everything that belongs together needs to be processed at once.
fn group_by_station<'a>(
    messages: impl Iterator<Item = &'a ChangeModulesCommand>,
) -> Vec<(StationEntity, Vec<&'a ModuleChanges>)> {
    let mut result: Vec<(StationEntity, Vec<&ModuleChanges>)> = Vec::new();
    for message in messages {
        match result
            .iter_mut()
            .find(|(station, _)| *station == message.station)
        {
            Some((_, changes)) => changes.push(&message.changes),
            None => result.push((message.station, vec![&message.changes])),
        }
    }
    result
}
