use crate::components::ship_behavior::ShipBehavior;
use crate::types::auto_mine_state::AutoMineState;
use crate::types::behavior_builder::BehaviorBuilder;
use crate::types::ship_behaviors::{
    AutoConstructBehavior, AutoHarvestBehavior, AutoMineBehavior, AutoTradeBehavior,
};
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
    /// Mine asteroids and sell their ore.
    MineAsteroids { ore: ItemId },
    /// Harvest gas giants and sell their gas.
    HarvestGas { gas: ItemId },
    /// Help at construction sites.
    Construct,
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
            ShipRole::MineAsteroids { ore } => BehaviorBuilder::AutoMine {
                mined_ore: ore,
                state,
            },
            ShipRole::HarvestGas { gas } => BehaviorBuilder::AutoHarvest {
                harvested_gas: gas,
                state,
            },
            ShipRole::Construct => BehaviorBuilder::AutoConstruct,
            ShipRole::HoldPosition => BehaviorBuilder::HoldPosition,
        }
    }
}

/// Finds out which [ShipRole] a ship has right now.
#[derive(QueryData)]
pub struct CurrentShipRole {
    is_trading: Has<ShipBehavior<AutoTradeBehavior>>,
    is_constructing: Has<ShipBehavior<AutoConstructBehavior>>,
    mining: Option<&'static ShipBehavior<AutoMineBehavior>>,
    harvesting: Option<&'static ShipBehavior<AutoHarvestBehavior>>,
}

impl CurrentShipRoleItem<'_, '_> {
    pub fn get(&self) -> ShipRole {
        if self.is_trading {
            ShipRole::Trade
        } else if self.is_constructing {
            ShipRole::Construct
        } else if let Some(behavior) = self.mining {
            ShipRole::MineAsteroids {
                ore: behavior.mined_ore,
            }
        } else if let Some(behavior) = self.harvesting {
            ShipRole::HarvestGas {
                gas: behavior.harvested_gas,
            }
        } else {
            ShipRole::HoldPosition
        }
    }
}
