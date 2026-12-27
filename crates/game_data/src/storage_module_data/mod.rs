mod storage_module;

use crate::{Id, Manifest, create_id_constants};
pub use storage_module::StorageModuleData;

pub type StorageModuleId = Id<StorageModuleData>;

/// Contains all parsed Storage Modules.
pub type StorageModuleManifest = Manifest<StorageModuleData>;

create_id_constants!(StorageModuleId, STORAGE_MODULE_T0);
