//! Data that's dynamically created and indexed whilst playing and needs to be persisted in between sessions.

pub mod ship_configs;

pub use ship_configs::{
    ShipConfigId, ShipConfiguration, ShipConfigurationAddedEvent, ShipConfigurationManifest,
    ShipTemplate, ShipTemplateId, StartingTemplates,
};
