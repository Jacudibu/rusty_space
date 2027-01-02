mod asteroid_data_struct;

use crate::{Id, ItemId, Manifest, create_id_constants};
pub use asteroid_data_struct::AsteroidData;

pub type AsteroidDataId = Id<AsteroidData>;

/// Contains the parsed definitions and spawn instructions for all kinds of asteroids.
pub type AsteroidManifest = Manifest<AsteroidData>;

create_id_constants!(AsteroidDataId, IRON_ASTEROID);
create_id_constants!(AsteroidDataId, CRYSTAL_ASTEROID);
create_id_constants!(AsteroidDataId, COPPER_ASTEROID);
create_id_constants!(AsteroidDataId, COBALT_ASTEROID);

impl AsteroidManifest {
    /// What asteroids with this ore look like.
    pub fn made_of(&self, ore: &ItemId) -> Option<AsteroidDataId> {
        let asteroids = self.iter().filter(|(_, x)| x.material == *ore);
        asteroids.map(|(id, _)| *id).min()
    }
}
