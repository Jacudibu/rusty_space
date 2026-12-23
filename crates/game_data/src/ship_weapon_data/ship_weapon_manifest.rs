use crate::ShipWeaponData;
use crate::generic_manifest_without_raw_data::GenericManifestWithoutRawData;

/// Contains all parsed Ship Weapon Modules.
pub type ShipWeaponManifest = GenericManifestWithoutRawData<ShipWeaponData>;
