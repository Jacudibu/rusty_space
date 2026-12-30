use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Query, With};
use common::components::celestials::{Celestial, Planet};
use common::components::{HasColony, InSector};
use common::sector_ownership::SectorOwnership;
use common::types::persistent_entity_id::PersistentFactionId;
use std::fmt::{Display, Formatter};

/// Knows where colonies can be founded.
#[derive(SystemParam)]
pub struct FreePlanets<'w, 's> {
    planets: Query<'w, 's, (&'static InSector<Celestial>, Has<HasColony>), With<Planet>>,
    ownership: SectorOwnership<'w, 's>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FoundingError {
    /// Nobody can settle on stars and gas giants.
    NoSolidSurface,
    /// There's already a colony, or somebody is about to build one.
    AlreadyTaken,
    /// Someone else owns the sector, or its generator is dormant.
    SectorIsNotOurs,
}

impl Display for FoundingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSolidSurface => write!(f, "There's no solid surface to build on"),
            Self::AlreadyTaken => write!(f, "Somebody has already settled here"),
            Self::SectorIsNotOurs => write!(
                f,
                "You need to own the sector, so its generator has to be powered first"
            ),
        }
    }
}

impl FreePlanets<'_, '_> {
    /// Whether this faction may settle on this planet. The rules are the same as for stations.
    pub fn check(&self, faction: PersistentFactionId, planet: Entity) -> Result<(), FoundingError> {
        let planet = self.planets.get(planet);
        let (sector, is_taken) = planet.map_err(|_| FoundingError::NoSolidSurface)?;
        if is_taken {
            return Err(FoundingError::AlreadyTaken);
        }
        match self.ownership.owner_of(sector.sector()) == Some(faction) {
            true => Ok(()),
            false => Err(FoundingError::SectorIsNotOurs),
        }
    }
}
