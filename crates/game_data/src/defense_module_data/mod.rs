mod defense_module;
mod turret_set;

use crate::{Id, Manifest};
pub use defense_module::DefenseModuleData;
pub use turret_set::TurretSet;

pub type DefenseModuleId = Id<DefenseModuleData>;

/// Contains all parsed Defense Modules.
pub type DefenseModuleManifest = Manifest<DefenseModuleData>;
