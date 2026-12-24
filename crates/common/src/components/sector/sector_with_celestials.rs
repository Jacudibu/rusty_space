use crate::types::celestial_mass::CelestialMass;
use bevy::prelude::Component;

/// Marker Component for a [Sector](super::Sector) featuring celestials and orbit mechanics.
#[derive(Component)]
#[component(immutable)]
pub struct SectorWithCelestials {
    /// The mass which resides at the center of this sector and is used to calculate orbit mechanics.
    /// Usually that's a star, but... you never know!~
    pub center_mass: CelestialMass,
}

impl SectorWithCelestials {
    pub fn new(center_mass: CelestialMass) -> Self {
        Self { center_mass }
    }
}
