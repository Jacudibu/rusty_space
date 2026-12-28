mod production_module;

use crate::{Id, Manifest, create_id_constants};
pub use production_module::ProductionModuleData;

pub type ProductionModuleId = Id<ProductionModuleData>;

/// Contains all parsed Production Modules.
pub type ProductionModuleManifest = Manifest<ProductionModuleData>;

create_id_constants!(
    ProductionModuleId,
    SILICA_PRODUCTION_MODULE_T0,
    REFINED_METALS_PRODUCTION_MODULE_T0,
    WAFERS_PRODUCTION_MODULE_T0,
    SOLAR_PANELS_MODULE_T0
);
