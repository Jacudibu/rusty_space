mod building_costs;
mod planet_building;

use crate::{Id, Manifest, create_id_constants};
pub use building_costs::BuildingCosts;
pub use planet_building::{
    PlanetBuildingCategory, PlanetBuildingData, PlanetBuildingError, PlanetBuildingKind,
};

pub type PlanetBuildingId = Id<PlanetBuildingData>;

/// Contains all parsed Planet Buildings.
pub type PlanetBuildingManifest = Manifest<PlanetBuildingData>;

// Every colony starts with one of these
create_id_constants!(PlanetBuildingId, SPACEPORT);
