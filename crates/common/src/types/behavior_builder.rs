use crate::components::ship_behavior::ShipBehavior;
use crate::session_data::FleetId;
use crate::simulation_time::SimulationTimestamp;
use crate::types::auto_mine_state::AutoMineState;
use crate::types::persistent_entity_id::PersistentStationId;
use crate::types::ship_behaviors::{
    AllShipBehaviors, AssignedTradeBehavior, AutoConstructBehavior, AutoHarvestBehavior,
    AutoMineBehavior, AutoRecycleBehavior, AutoTradeBehavior, FleetBehavior, FleetReserveBehavior,
    GuardBehavior, HoldPositionBehavior,
};
use crate::types::trade_assignment::TradeAssignment;
use bevy::prelude::EntityCommands;
use game_data::ItemId;

/// TODO: Rename to BehaviorKind
/// Enum representing all ship behaviors.
pub enum BehaviorBuilder {
    AutoTrade,
    AssignedTrade {
        assignment: TradeAssignment,
    },
    AutoConstruct,
    AutoRecycle {
        station: Option<PersistentStationId>,
    },
    AutoMine {
        mined_ore: ItemId,
        state: AutoMineState,
    },
    AutoHarvest {
        state: AutoMineState,
        harvested_gas: ItemId,
    },
    Fleet {
        fleet: FleetId,
        is_with_fleet: bool,
        is_replacement: bool,
    },
    FleetReserve,
    Guard,
    HoldPosition,
}

impl BehaviorBuilder {
    // if we ever need to use something similar at multiple locations, there is an example
    // on how to generically implement this as an EntityCommands trait over at
    // the end of https://github.com/bevyengine/bevy/discussions/11409
    /// See [ShipBehavior::new] for `next_idle_update`.
    pub fn build_and_add_component(
        self,
        mut entity_commands: EntityCommands,
        next_idle_update: SimulationTimestamp,
    ) {
        match self {
            BehaviorBuilder::AutoTrade => {
                entity_commands.insert(ShipBehavior::new(AutoTradeBehavior {}, next_idle_update));
            }
            BehaviorBuilder::AssignedTrade { assignment } => {
                entity_commands.insert(ShipBehavior::new(
                    AssignedTradeBehavior { assignment },
                    next_idle_update,
                ));
            }
            BehaviorBuilder::AutoConstruct => {
                entity_commands.insert(ShipBehavior::new(
                    AutoConstructBehavior {},
                    next_idle_update,
                ));
            }
            BehaviorBuilder::AutoRecycle { station } => {
                entity_commands.insert(ShipBehavior::new(
                    AutoRecycleBehavior { station },
                    next_idle_update,
                ));
            }
            BehaviorBuilder::AutoMine { mined_ore, state } => {
                entity_commands.insert(ShipBehavior::new(
                    AutoMineBehavior { mined_ore, state },
                    next_idle_update,
                ));
            }
            BehaviorBuilder::AutoHarvest {
                state,
                harvested_gas,
            } => {
                entity_commands.insert(ShipBehavior::new(
                    AutoHarvestBehavior {
                        state,
                        harvested_gas,
                    },
                    next_idle_update,
                ));
            }
            BehaviorBuilder::Fleet {
                fleet,
                is_with_fleet,
                is_replacement,
            } => {
                entity_commands.insert(ShipBehavior::new(
                    FleetBehavior {
                        fleet,
                        is_with_fleet,
                        is_replacement,
                    },
                    next_idle_update,
                ));
            }
            BehaviorBuilder::FleetReserve => {
                entity_commands
                    .insert(ShipBehavior::new(FleetReserveBehavior {}, next_idle_update));
            }
            BehaviorBuilder::Guard => {
                entity_commands.insert(ShipBehavior::new(GuardBehavior {}, next_idle_update));
            }
            BehaviorBuilder::HoldPosition => {
                entity_commands
                    .insert(ShipBehavior::new(HoldPositionBehavior {}, next_idle_update));
            }
        };
    }

    /// Same as [Self::build_and_add_component], but for ships that already have another behavior.
    pub fn build_and_replace_component(
        self,
        mut entity_commands: EntityCommands,
        next_idle_update: SimulationTimestamp,
    ) {
        entity_commands.remove::<AllShipBehaviors>();
        self.build_and_add_component(entity_commands, next_idle_update);
    }
}
