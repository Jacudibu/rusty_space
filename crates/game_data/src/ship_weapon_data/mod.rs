mod ship_weapon;

use crate::{Id, Manifest, create_id_constants};
pub use ship_weapon::ShipWeaponData;

pub type ShipWeaponId = Id<ShipWeaponData>;

/// Contains all parsed Ship Weapons.
pub type ShipWeaponManifest = Manifest<ShipWeaponData>;

create_id_constants!(
    ShipWeaponId,
    CONSTRUCTION_TOOL,
    ORE_MINING_LASER,
    GAS_COLLECTOR
);
