//! Data that's dynamically created and indexed whilst playing and needs to be persisted in between sessions.

mod fleet_requests;
mod fleets;
pub mod ship_configs;
mod wars;

pub use fleet_requests::{FleetRequests, FleetStrengths};
pub use fleets::{Fleet, FleetId, FleetOrder, FleetSupplies, Fleets, QueuedFleetOrder};
pub use ship_configs::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
    ShipTemplateChangedEvent, ShipTemplateId, StartingTemplates,
};
pub use wars::Wars;
