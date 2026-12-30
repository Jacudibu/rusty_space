mod planet_climate;

use crate::{Id, Manifest, create_id_constants};
pub use planet_climate::{MiningSpeedOverride, PlanetClimateData};

pub type PlanetClimateId = Id<PlanetClimateData>;

/// Contains the parsed definitions of all climates. There's always exactly one for each of the ids below.
pub type PlanetClimateManifest = Manifest<PlanetClimateData>;

create_id_constants!(
    PlanetClimateId,
    MOLTEN_CLIMATE,
    HOT_CLIMATE,
    TEMPERATE_CLIMATE,
    COLD_CLIMATE
);
