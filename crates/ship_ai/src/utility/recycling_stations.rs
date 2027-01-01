use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query};
use common::components::{Owner, Station, StationExtensions};
use common::constants;
use common::sector_ownership::SectorOwnership;
use common::types::entity_wrappers::{ShipEntity, StationEntity};
use common::types::persistent_entity_id::PersistentStationId;
use common::types::sector_position::SectorPosition;
use navigation::Distances;

/// A station, and where it is.
pub(crate) type RecyclingStation = (PersistentStationId, StationEntity, SectorPosition);

/// Returns the station that's the closest to this position, and how far away it is. None if it isn't possible to get to any of
/// them.
pub(crate) fn find_closest_station(
    stations: &[RecyclingStation],
    position: SectorPosition,
    distances: &mut Distances,
) -> Option<(u32, StationEntity)> {
    let stations = stations.iter().filter_map(|(id, station, to)| {
        let distance = distances.between(position, *to)?;
        Some((distance, *id, *station))
    });
    let closest = stations.min_by_key(|(distance, id, _)| (*distance, *id));
    closest.map(|(distance, _, station)| (distance, station))
}

/// Whether any of the stations is going to pull in something at this position, even if it has to wait for a while. There's no
/// need to get it any closer.
pub(crate) fn is_within_reach(stations: &[RecyclingStation], position: &SectorPosition) -> bool {
    let range = constants::TRACTOR_BEAM_RANGE_OF_STATIONS;
    (stations.iter()).any(|(_, _, station)| position.is_within(station, range))
}

/// Finds stations which are able to take wrecks apart.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct RecyclingStations<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static Owner,
            &'static StationExtensions,
            &'static SectorPosition,
        ),
    >,
    owners: Query<'w, 's, &'static Owner>,
    ownership: SectorOwnership<'w, 's>,
}

impl RecyclingStations<'_, '_> {
    /// Only stations of the same faction accept a wreck, and only if there's a module for it.
    /// Without any power, it has to wait over there.
    pub(crate) fn may_be_used_by(&self, ship: ShipEntity, station: StationEntity) -> bool {
        let (Ok(owner), Ok((_, _, owner_of_station, extensions, _))) = (
            self.owners.get(ship.into()),
            self.stations.get(station.into()),
        ) else {
            return false;
        };
        owner.faction_id == owner_of_station.faction_id && !extensions.recycling_modules.is_empty()
    }

    /// Every station that's able to take care of a wreck right now, in no particular order.
    pub(crate) fn available_to(&self, ship: ShipEntity) -> impl Iterator<Item = RecyclingStation> {
        let stations = self.stations.iter();
        let stations = stations
            .map(|(entity, station, _, _, position)| (station.id, entity.into(), *position));
        stations
            .filter(move |(_, x, _)| self.may_be_used_by(ship, *x) && self.ownership.has_power(*x))
    }
}
