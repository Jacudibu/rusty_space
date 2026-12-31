use bevy::ecs::query::QueryData;
use bevy::prelude::{Commands, Entity, Has, Name, Query, Res, ResMut, Without, error};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    ConstantOrbit, ConstructionSite, Health, OnPlanet, Station, StationExtensions,
};
use common::producers::ColonyClimate;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::ConstructionSiteIdMap;
use common::types::module_counts::ModuleCounts;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::station_repairs::StationRepairs;
use economy::{BuyOrders, Inventory, TradeOrder};
use entity_spawners::spawn_station::{
    ConstructionSiteSpawnData, create_buy_orders_for_remaining_materials, spawn_construction_site,
};
use game_data::{BuildingCosts, ConstructableModules, ItemManifest};

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct DamagedStation {
    entity: Entity,
    station: &'static mut Station,
    health: &'static Health,
    name: &'static Name,
    position: &'static SectorPosition,
    orbit: Option<&'static ConstantOrbit>,
    extensions: &'static StationExtensions,
    production: Option<&'static ProductionFacility>,
    shipyard: Option<&'static Shipyard>,
    climate: Option<&'static ColonyClimate>,
    is_colony: Has<OnPlanet>,
}

impl DamagedStationItem<'_, '_> {
    /// Nobody starts in the middle of a fight. If there aren't any modules yet, there's also nothing to repair.
    fn needs_repairs(&self, time: &SimulationTime) -> bool {
        self.health.missing_hull() > 0
            && !self.health.is_destroyed()
            && !self.health.is_under_attack(time.now())
            && (!self.is_colony || self.extensions.has_spaceport())
    }
}

/// Repairs are the first thing a construction site takes care of. Without one, there's going to be a new one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn request_repairs(
    mut commands: Commands,
    time: Res<SimulationTime>,
    mut stations: Query<DamagedStation, Without<ConstructionSite>>,
    mut sites: Query<(&mut ConstructionSite, &mut BuyOrders, &Inventory), Without<Station>>,
    mut construction_site_ids: ResMut<ConstructionSiteIdMap>,
    mut next_ids: ResMut<NextPersistentIds>,
    modules: ConstructableModules,
    items: Res<ItemManifest>,
) {
    let damaged = stations.iter_mut().filter(|x| x.needs_repairs(&time));
    let mut damaged: Vec<_> = damaged.collect();
    damaged.sort_by_key(|x| x.station.id);

    for mut damaged in damaged {
        let counts = ModuleCounts::new(damaged.extensions, damaged.production, damaged.shipyard);
        if counts.is_empty() {
            continue;
        }
        let new_repairs = || StationRepairs::new(damaged.health.missing_hull(), &counts, &modules);

        if let Some(site) = damaged.station.construction_site {
            let Ok((mut site, mut buy_orders, inventory)) = sites.get_mut(site.into()) else {
                error!("Construction site {site:?} is gone!");
                continue;
            };
            if site.repairs.is_some() {
                continue;
            }
            site.repairs = Some(new_repairs());
            *buy_orders = create_buy_orders_for_remaining_materials(
                site.repairs.as_ref(),
                &site.build_order,
                site.costs,
                &modules,
                &items,
            );
            buy_orders.update(inventory, &items);
            continue;
        }

        let costs = damaged.climate.map(|x| BuildingCosts {
            climate: x.0,
            existing_buildings: counts.buildings(),
        });
        let data = ConstructionSiteSpawnData::new(
            next_ids.construction_site(),
            Some(new_repairs()),
            Vec::new(),
            costs,
            &modules,
            &items,
        );
        damaged.station.construction_site = Some(spawn_construction_site(
            &mut commands,
            &mut construction_site_ids,
            damaged.name,
            *damaged.position,
            damaged.entity.into(),
            damaged.orbit.copied(),
            data,
        ));
    }
}
