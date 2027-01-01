use bevy::ecs::system::SystemParam;
use bevy::prelude::{Name, Query, Res};
use common::components::{
    Generator, InSector, LocalPlayerFaction, Owner, Sector, Station, StationExtensions,
};
use common::types::entity_id_map::{SectorIdMap, StationIdMap};
use common::types::persistent_entity_id::PersistentStationId;
use common::types::trade_assignment::{SuppliedBuilding, TradeJob};

/// Knows which buildings the ships of the local player could work for.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct OurBuildings<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    stations: Query<'w, 's, (&'static Station, &'static Owner, &'static StationExtensions)>,
    generators: Query<
        'w,
        's,
        (
            &'static Generator,
            &'static InSector<Generator>,
            Option<&'static Owner>,
        ),
    >,
    sectors: Query<'w, 's, &'static Sector>,
    names: Query<'w, 's, &'static Name>,
    station_ids: Res<'w, StationIdMap>,
    sector_ids: Res<'w, SectorIdMap>,
}

impl OurBuildings<'_, '_> {
    /// Everything that makes sense for this job, together with its name, and sorted by that.
    ///
    /// There are lots of dormant generators, so these are only part of it if we want to have their sectors.
    /// The menu for right clicks also works for all the others.
    pub fn for_job(&self, job: TradeJob) -> Vec<(String, SuppliedBuilding)> {
        let mut stations: Vec<_> = self
            .stations
            .iter()
            .filter(|(_, owner, _)| self.faction.owns(owner))
            .map(|(station, ..)| station.id)
            .collect();
        stations.sort_unstable();
        let mut sectors: Vec<_> = self
            .generators
            .iter()
            .filter(|(generator, _, owner)| match owner {
                Some(owner) => self.faction.owns(owner),
                None => generator.suppliers.contains(&self.faction.faction_id),
            })
            .filter_map(|(_, sector, _)| self.sectors.get(sector.sector().into()).ok())
            .map(|x| x.coordinate)
            .collect();
        sectors.sort_unstable_by_key(|x| (x.x, x.y));

        let stations = stations.into_iter().map(SuppliedBuilding::Station);
        let generators = sectors.into_iter().map(SuppliedBuilding::Generator);
        let mut buildings: Vec<_> = stations
            .chain(generators)
            .filter(|x| job.assign_to(*x).is_some())
            .map(|x| (self.name_of(x), x))
            .collect();
        // Buildings with the same name stay in the same order
        buildings.sort_by(|(a, _), (b, _)| a.cmp(b));
        buildings
    }

    /// Every station that's able to take wrecks apart, in the same order as in [Self::for_job].
    pub fn with_recycling_modules(&self) -> Vec<(String, PersistentStationId)> {
        let stations = self.stations.iter().filter(|(_, owner, extensions)| {
            self.faction.owns(owner) && !extensions.recycling_modules.is_empty()
        });
        let mut stations: Vec<_> = stations
            .map(|(station, ..)| {
                (
                    self.name_of(SuppliedBuilding::Station(station.id)),
                    station.id,
                )
            })
            .collect();
        stations.sort();
        stations
    }

    /// It might be gone already. All generators share the same name, so their sector is more important.
    pub fn name_of(&self, building: SuppliedBuilding) -> String {
        let entity = match building {
            SuppliedBuilding::Station(id) => self.station_ids.get_entity(&id).map(|x| (*x).into()),
            SuppliedBuilding::Generator(sector) => {
                self.sector_ids.get_entity(&sector).map(|x| (*x).into())
            }
        };
        let name = entity.and_then(|x| self.names.get(x).ok());
        let name = name.map_or("[Destroyed]", |x| x.as_str());
        match building {
            SuppliedBuilding::Station(_) => name.to_string(),
            SuppliedBuilding::Generator(_) => format!("Generator of {name}"),
        }
    }
}
