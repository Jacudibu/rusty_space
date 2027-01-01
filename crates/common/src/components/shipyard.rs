use crate::session_data::{FleetId, ShipConfigId, ShipTemplateId};
use crate::simulation_time::SimulationTimestamp;
use crate::types::ship_order::ShipOrder;
use bevy::prelude::Component;
use game_data::ShipyardModuleId;
use std::collections::BTreeMap;

/// A component on [StationEntity]s which keeps track of ship building modules and requests.
#[derive(Component)]
pub struct Shipyard {
    /// The available modules which have been constructed at this shipyard.
    /// Sorted, so the next ship always ends up in the same one.
    pub modules: BTreeMap<ShipyardModuleId, ShipyardModule>,

    /// The ships which are queued to be built in the near future at this shipyard.
    pub queue: Vec<ShipOrder>,

    /// Whether modules without any orders of their own build whatever our fleets are missing.
    pub is_supplying_fleets: bool,
}

impl Default for Shipyard {
    fn default() -> Self {
        Self {
            modules: Default::default(),
            queue: Default::default(),
            is_supplying_fleets: true,
        }
    }
}

pub struct ShipyardModule {
    /// How many instances of this module exist
    pub amount: u32,

    /// A list of ship orders which are actively being built right now
    pub active: Vec<OngoingShipConstructionOrder>,
}

impl Default for ShipyardModule {
    fn default() -> Self {
        Self {
            amount: 1,
            active: Default::default(),
        }
    }
}

impl Shipyard {
    /// What's being built for fleets right now.
    pub fn ships_for_fleets(&self) -> impl Iterator<Item = (FleetId, ShipTemplateId)> {
        let ships = self.modules.values().flat_map(|x| &x.active);
        ships.filter_map(|x| Some((x.fleet?, x.ship_config.id)))
    }
}

/// Holds data detailing one specific ship that's currently being worked on within a shipyard.
pub struct OngoingShipConstructionOrder {
    /// The [ShipConfigId] of the built ship.
    pub ship_config: ShipConfigId,

    /// Who has requested this ship. It's part of the queue otherwise.
    pub fleet: Option<FleetId>,

    /// A timestamp when this order is supposed to be completed.
    pub finished_at: SimulationTimestamp,
}
