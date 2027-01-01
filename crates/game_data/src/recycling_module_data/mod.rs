mod recycling_module;

use crate::{Id, Manifest};
pub use recycling_module::RecyclingModuleData;

pub type RecyclingModuleId = Id<RecyclingModuleData>;

pub const RECYCLING_MODULE_T1_ID: RecyclingModuleId =
    RecyclingModuleId::from_name("recycling_module_t1");

/// Contains all parsed Recycling Modules.
pub type RecyclingModuleManifest = Manifest<RecyclingModuleData>;
