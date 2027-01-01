use crate::components::ship_behavior::ShipBehavior;
use crate::session_data::FleetId;
use crate::types::auto_mine_state::AutoMineState;
use crate::types::persistent_entity_id::PersistentStationId;
use crate::types::trade_assignment::TradeAssignment;
use game_data::ItemId;

/// Marker trait to define that a struct may be used as a ShipBehavior during simulation.
pub trait ShipBehaviorData: Send + Sync {}

/// Ships with this behavior will only trade for a single building.
pub struct AssignedTradeBehavior {
    pub assignment: TradeAssignment,
}
impl ShipBehaviorData for AssignedTradeBehavior {}

/// Ships with this behavior will automatically search out construction sites and share their build power.
pub struct AutoConstructBehavior {}
impl ShipBehaviorData for AutoConstructBehavior {}

/// Ships with this behavior will alternate between harvesting gas from gas giants and selling their inventory to stations.
pub struct AutoHarvestBehavior {
    // TODO: Maybe(?) could just be AutoMineBehavior<T> with T: MineAsteroid | HarvestGas
    pub harvested_gas: ItemId,
    pub state: AutoMineState,
}
impl ShipBehaviorData for AutoHarvestBehavior {}

/// Ships with this behavior will alternate between mining asteroids and selling off their inventory.
pub struct AutoMineBehavior {
    pub mined_ore: ItemId,
    pub state: AutoMineState,
}
impl ShipBehaviorData for AutoMineBehavior {}

/// Ships with this behavior will tug wrecks to stations which are able to recycle them.
pub struct AutoRecycleBehavior {
    /// If there's none, every wreck ends up at the station that's the closest to it.
    pub station: Option<PersistentStationId>,
}
impl ShipBehaviorData for AutoRecycleBehavior {}

/// Ships with this behavior will attempt to buy low and sell high.
pub struct AutoTradeBehavior {}
impl ShipBehaviorData for AutoTradeBehavior {}

/// Ships with this behavior do whatever their fleet is told to do.
pub struct FleetBehavior {
    pub fleet: FleetId,
    /// Whoever isn't there yet has to catch up with the others first.
    pub is_with_fleet: bool,
    /// The fleet has requested this ship, and it hasn't arrived yet.
    pub is_replacement: bool,
}
impl ShipBehaviorData for FleetBehavior {}

/// Ships with this behavior wait until a fleet needs them.
pub struct FleetReserveBehavior {}
impl ShipBehaviorData for FleetReserveBehavior {}

/// Ships with this behavior will attack every enemy inside their sector.
pub struct GuardBehavior {}
impl ShipBehaviorData for GuardBehavior {}

/// Ships with this behavior will do nothing on their own.
pub struct HoldPositionBehavior {}
impl ShipBehaviorData for HoldPositionBehavior {}

/// Every behavior there is. A ship always has exactly one of them, so all others need to be removed before it gets a new one.
pub type AllShipBehaviors = (
    ShipBehavior<AssignedTradeBehavior>,
    ShipBehavior<AutoConstructBehavior>,
    ShipBehavior<AutoHarvestBehavior>,
    ShipBehavior<AutoMineBehavior>,
    ShipBehavior<AutoRecycleBehavior>,
    ShipBehavior<AutoTradeBehavior>,
    ShipBehavior<FleetBehavior>,
    ShipBehavior<FleetReserveBehavior>,
    ShipBehavior<GuardBehavior>,
    ShipBehavior<HoldPositionBehavior>,
);
