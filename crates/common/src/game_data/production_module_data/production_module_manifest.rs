use crate::game_data::ProductionModuleData;
use crate::game_data::generic_manifest_without_raw_data::GenericManifestWithoutRawData;

/// Contains all parsed Production Modules.
pub type ProductionModuleManifest = GenericManifestWithoutRawData<ProductionModuleData>;
