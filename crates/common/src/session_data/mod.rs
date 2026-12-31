//! Data that's dynamically created and indexed whilst playing and needs to be persisted in between sessions.

mod fleets;
pub mod ship_configs;
mod wars;

pub use fleets::{Fleet, FleetId, FleetOrder, FleetSupplies, Fleets};
pub use ship_configs::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
    ShipTemplateChangedEvent, ShipTemplateId, StartingTemplates,
};
pub use wars::Wars;
