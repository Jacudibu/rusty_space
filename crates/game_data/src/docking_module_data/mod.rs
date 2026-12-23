mod docking_module;

use crate::create_id_constants;
use crate::generic_manifest_without_raw_data::GenericManifestWithoutRawData;
use leafwing_manifest::identifier::Id;

pub use docking_module::DockingModuleData;

pub type DockingModuleId = Id<DockingModuleData>;

/// Contains all parsed Docking Modules.
pub type DockingModuleManifest = GenericManifestWithoutRawData<DockingModuleData>;

create_id_constants!(DockingModuleId, DOCKING_MODULE);
