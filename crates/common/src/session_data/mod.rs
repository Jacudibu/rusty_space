//! Data that's dynamically created and indexed whilst playing and needs to be persisted in between sessions.

pub mod ship_configs;
mod wars;

pub use ship_configs::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
    ShipTemplateChangedEvent, ShipTemplateId, StartingTemplates,
};
pub use wars::Wars;
