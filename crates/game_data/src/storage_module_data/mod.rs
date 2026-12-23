mod storage_module;

use crate::create_id_constants;
use crate::generic_manifest_without_raw_data::GenericManifestWithoutRawData;
use leafwing_manifest::identifier::Id;

pub use storage_module::StorageModuleData;

pub type StorageModuleId = Id<StorageModuleData>;

/// Contains all parsed Storage Modules.
pub type StorageModuleManifest = GenericManifestWithoutRawData<StorageModuleData>;

create_id_constants!(StorageModuleId, STORAGE_MODULE);
