mod shipyard_module;

use crate::{Id, Manifest, create_id_constants};
pub use shipyard_module::ShipyardModuleData;

pub type ShipyardModuleId = Id<ShipyardModuleData>;

/// Contains all parsed Shipyard Modules.
pub type ShipyardModuleManifest = Manifest<ShipyardModuleData>;

create_id_constants!(ShipyardModuleId, MOCK_SHIPYARD_MODULE);
