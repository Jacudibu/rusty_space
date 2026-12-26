mod production_module;

use crate::{Id, Manifest, create_id_constants};
pub use production_module::ProductionModuleData;

pub type ProductionModuleId = Id<ProductionModuleData>;

/// Contains all parsed Production Modules.
pub type ProductionModuleManifest = Manifest<ProductionModuleData>;

create_id_constants!(
    ProductionModuleId,
    SILICA_PRODUCTION_MODULE,
    REFINED_METALS_PRODUCTION_MODULE,
    WAFERS_PRODUCTION_MODULE,
    SOLAR_PANELS_MODULE
);
