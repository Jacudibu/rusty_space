mod docking_module;

use crate::{Id, Manifest, create_id_constants};
pub use docking_module::DockingModuleData;

pub type DockingModuleId = Id<DockingModuleData>;

/// Contains all parsed Docking Modules.
pub type DockingModuleManifest = Manifest<DockingModuleData>;

create_id_constants!(DockingModuleId, DOCKING_MODULE_T0);
