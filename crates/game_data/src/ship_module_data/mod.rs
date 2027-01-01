mod ship_module;

use crate::{Id, Manifest, create_id_constants};
pub use ship_module::{BayKind, GunKind, ShipModuleData, ShipModuleEffect, ShipModuleVersion};

pub type ShipModuleId = Id<ShipModuleData>;

/// Contains everything that fits into the slots of a ship.
pub type ShipModuleManifest = Manifest<ShipModuleData>;

create_id_constants!(
    ShipModuleId,
    CARGO_BAY,
    CONSTRUCTION_TOOL,
    GAS_COLLECTOR,
    GAS_TANK,
    ORE_BAY,
    ORE_MINING_LASER,
    TRACTOR_BEAM
);
