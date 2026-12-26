use crate::components::{InSector, Owner, Sector, Station};
use crate::types::entity_wrappers::{SectorEntity, StationEntity};
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, With};

/// Knows who owns which sector, and what follows from that.
#[derive(SystemParam)]
pub struct SectorOwnership<'w, 's> {
    sectors: Query<'w, 's, &'static Owner, With<Sector>>,
    stations: Query<'w, 's, (&'static Owner, &'static InSector<Station>)>,
}

impl SectorOwnership<'_, '_> {
    /// Returns None if the sector is neutral, which means that its generator is dormant.
    pub fn owner_of(&self, sector: SectorEntity) -> Option<PersistentFactionId> {
        self.sectors.get(sector.into()).ok().map(|x| x.faction_id)
    }

    /// Stations are only able to produce and build things for as long as their faction powers the generator of the sector.
    /// Ships may dock and exchange goods either way.
    pub fn has_power(&self, station: StationEntity) -> bool {
        self.stations
            .get(station.into())
            .is_ok_and(|(owner, sector)| self.owner_of(sector.sector()) == Some(owner.faction_id))
    }
}
