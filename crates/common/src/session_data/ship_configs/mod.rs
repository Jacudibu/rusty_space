mod evil_ships;
mod gun_stats;
mod repairs;
mod ship_configuration;
mod ship_configuration_manifest;
mod ship_design;
mod ship_template;
mod ship_template_change;
mod starting_templates;
mod version;
mod versioned_id;

use game_data::{Id, create_id_constants};

use crate::session_data::ship_configs::versioned_id::VersionedId;
pub use {
    evil_ships::EVIL_SHIPS, evil_ships::EvilShip, gun_stats::FiringArc, gun_stats::GunStats,
    ship_configuration::EngineStats, ship_configuration::ShipConfiguration,
    ship_configuration::ShipConfigurationComputedStats,
    ship_configuration_manifest::ShipConfigurationManifest,
    ship_configuration_manifest::ShipTemplateChangedEvent, ship_design::ShipDesign,
    ship_design::ShipDesignError, ship_template::ShipTemplate,
    ship_template_change::ShipTemplateChange, ship_template_change::ShipTemplateError,
    starting_templates::StartingTemplates, version::Version,
};

/// Identifies a [ShipTemplate], no matter how often it has been changed.
pub type ShipTemplateId = Id<ShipTemplate>;

/// Identifies one of the versions of a [ShipTemplate], which is what a ship actually looks like.
pub type ShipConfigId = VersionedId<ShipTemplate>;

// Only used by tests, see [ShipConfigurationManifest::mock_data]
create_id_constants!(
    ShipConfigId,
    MOCK_TRANSPORT_SHIP_CONFIG,
    MOCK_MINING_SHIP_CONFIG,
    MOCK_HARVESTING_SHIP_CONFIG,
    MOCK_CONSTRUCTION_SHIP_CONFIG
);
