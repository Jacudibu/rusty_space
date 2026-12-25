mod asteroid_data_struct;
mod raw_asteroid_data;

use crate::{Id, Manifest, create_id_constants};
pub use asteroid_data_struct::AsteroidData;

pub type AsteroidDataId = Id<AsteroidData>;

/// Contains the parsed definitions and spawn instructions for all kinds of asteroids.
pub type AsteroidManifest = Manifest<AsteroidData>;

create_id_constants!(AsteroidDataId, IRON_ASTEROID);
create_id_constants!(AsteroidDataId, CRYSTAL_ASTEROID);
