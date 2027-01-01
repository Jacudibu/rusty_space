use crate::components::ship_behavior::ShipBehavior;
use crate::session_data::FleetId;
use crate::types::auto_mine_state::AutoMineState;
use crate::types::behavior_builder::BehaviorBuilder;
use crate::types::persistent_entity_id::PersistentStationId;
use crate::types::ship_behaviors::{
    AssignedTradeBehavior, AutoConstructBehavior, AutoHarvestBehavior, AutoMineBehavior,
    AutoRecycleBehavior, AutoTradeBehavior, FleetBehavior, FleetReserveBehavior, GuardBehavior,
};
use crate::types::trade_assignment::TradeAssignment;
use bevy::ecs::query::QueryData;
use bevy::prelude::Has;
use game_data::ItemId;
use serde::{Deserialize, Serialize};

/// What a ship does on its own whenever it has nothing else to do. The owner of the ship gets to choose.
///
/// The matching [ShipBehavior] takes care of everything else, such as remembering what the ship is up to right now.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShipRole {
    /// Buy low and sell high.
    Trade,
    /// Same, but only for a single building.
    AssignedTrade(TradeAssignment),
    /// Mine asteroids and sell their ore.
    MineAsteroids { ore: ItemId },
    /// Harvest gas giants and sell their gas.
    HarvestGas { gas: ItemId },
    /// Help at construction sites.
    Construct,
    /// Tug wrecks to this station, or to whichever recycling station is the closest to each of them.
    Recycle {
        station: Option<PersistentStationId>,
    },
    /// Do whatever this fleet is told to do.
    Fleet(FleetId),
    /// Stay here until a fleet needs another ship like this one, then join it.
    FleetReserve,
    /// Attack every enemy inside this sector.
    Guard,
    /// Stay here and wait for orders.
    HoldPosition,
}

/// What new ships are going to do, until their owner comes up with something else.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum DefaultShipRole {
    /// Mine whatever ore is the closest to the shipyard.
    MineClosestOre,
    /// Harvest whatever gas is the closest to the shipyard.
    HarvestClosestGas,
    /// Always the same, no matter where they were built.
    Fixed(ShipRole),
}

impl From<ShipRole> for DefaultShipRole {
    fn from(role: ShipRole) -> Self {
        Self::Fixed(role)
    }
}

impl From<ShipRole> for BehaviorBuilder {
    fn from(role: ShipRole) -> Self {
        // They'll notice on their own if there's no space left
        let state = AutoMineState::Mining;
        match role {
            ShipRole::Trade => BehaviorBuilder::AutoTrade,
            ShipRole::AssignedTrade(assignment) => BehaviorBuilder::AssignedTrade { assignment },
            ShipRole::MineAsteroids { ore } => BehaviorBuilder::AutoMine {
                mined_ore: ore,
                state,
            },
            ShipRole::HarvestGas { gas } => BehaviorBuilder::AutoHarvest {
                harvested_gas: gas,
                state,
            },
            ShipRole::Construct => BehaviorBuilder::AutoConstruct,
            ShipRole::Recycle { station } => BehaviorBuilder::AutoRecycle { station },
            ShipRole::Fleet(fleet) => BehaviorBuilder::Fleet {
                fleet,
                // They find out on their own if everybody is already there
                is_with_fleet: false,
                is_replacement: false,
            },
            ShipRole::FleetReserve => BehaviorBuilder::FleetReserve,
            ShipRole::Guard => BehaviorBuilder::Guard,
            ShipRole::HoldPosition => BehaviorBuilder::HoldPosition,
        }
    }
}

/// Finds out which [ShipRole] a ship has right now.
#[derive(QueryData)]
pub struct CurrentShipRole {
    is_trading: Has<ShipBehavior<AutoTradeBehavior>>,
    assigned_trading: Option<&'static ShipBehavior<AssignedTradeBehavior>>,
    is_constructing: Has<ShipBehavior<AutoConstructBehavior>>,
    recycling: Option<&'static ShipBehavior<AutoRecycleBehavior>>,
    mining: Option<&'static ShipBehavior<AutoMineBehavior>>,
    in_fleet: Option<&'static ShipBehavior<FleetBehavior>>,
    is_in_reserve: Has<ShipBehavior<FleetReserveBehavior>>,
    is_guarding: Has<ShipBehavior<GuardBehavior>>,
    harvesting: Option<&'static ShipBehavior<AutoHarvestBehavior>>,
}

impl CurrentShipRoleItem<'_, '_> {
    /// Whether the ship has a job in the economy, instead of just waiting for orders or fighting.
    pub fn is_working(&self) -> bool {
        !matches!(
            self.get(),
            ShipRole::Fleet(_) | ShipRole::FleetReserve | ShipRole::Guard | ShipRole::HoldPosition
        )
    }

    /// The fleet this ship is a part of.
    pub fn fleet(&self) -> Option<FleetId> {
        self.in_fleet.map(|x| x.fleet)
    }

    pub fn get(&self) -> ShipRole {
        if self.is_trading {
            ShipRole::Trade
        } else if let Some(behavior) = self.assigned_trading {
            ShipRole::AssignedTrade(behavior.assignment)
        } else if self.is_constructing {
            ShipRole::Construct
        } else if let Some(behavior) = self.recycling {
            ShipRole::Recycle {
                station: behavior.station,
            }
        } else if let Some(behavior) = self.mining {
            ShipRole::MineAsteroids {
                ore: behavior.mined_ore,
            }
        } else if let Some(behavior) = self.harvesting {
            ShipRole::HarvestGas {
                gas: behavior.harvested_gas,
            }
        } else if let Some(fleet) = self.fleet() {
            ShipRole::Fleet(fleet)
        } else if self.is_in_reserve {
            ShipRole::FleetReserve
        } else if self.is_guarding {
            ShipRole::Guard
        } else {
            ShipRole::HoldPosition
        }
    }
}
