use crate::ProductionModuleData;
use crate::generic_manifest_without_raw_data::GenericManifestWithoutRawData;

/// Contains all parsed Production Modules.
pub type ProductionModuleManifest = GenericManifestWithoutRawData<ProductionModuleData>;
