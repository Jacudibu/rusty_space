use crate::simulation_time::SimulationTimestamp;
use crate::types::entity_wrappers::{
    AsteroidEntity, CelestialEntity, ConstructionSiteEntity, GateEntity, SectorEntity, ShipEntity,
    StationEntity, TypedEntity, WreckEntity,
};
use crate::types::gate_traversal_state::GateTraversalState;
use crate::types::sector_position::SectorPosition;
use bevy::math::Vec2;
use economy::ExchangeWareData;
use game_data::ItemId;
use std::fmt::Debug;

/// Marker trait to define that a struct may be used as a ShipTask during simulation.
pub trait ShipTaskData: Clone + Debug + Send + Sync + 'static {}

/// Ships with this task stay close to their target and face it, until it's gone. That's either a ship or a station.
/// Their guns don't need that to fire at somebody, but the ones that only fire forward prefer the target of this.
#[derive(Clone, Debug)]
pub struct Attack {
    pub target: TypedEntity,
    /// Whether the ship follows its target through gates. Otherwise, it lets them go.
    pub pursue: bool,
}
impl ShipTaskData for Attack {}

/// A ship with this task will be idle until it receives a signal through an event.
#[derive(Clone, Debug)]
pub struct AwaitingSignal {
    /// The entity which is going to send the signal.
    pub from: TypedEntity,
    /// What are we waiting for?
    pub goal: RequestAccessGoal,
}
impl ShipTaskData for AwaitingSignal {}

/// Ships with this task are actively working on a construction site.
#[derive(Clone, Debug)]
pub struct Construct {
    pub target: ConstructionSiteEntity,
}
impl ShipTaskData for Construct {}

/// Ships with this task are currently docking at the specified target entity.
/// They'll move into the target and scale out of existence, after which this task will be completed.
#[derive(Clone, Debug)]
pub struct DockAtEntity {
    /// The Entity this ship is currently docking at.
    pub target: TypedEntity,
}
impl ShipTaskData for DockAtEntity {}

/// Ships with this task are currently trading wares with the station they are docked at, or with the construction site of the
/// colony whose spaceport they are docked at.
/// Everyone else doesn't need docking bays, that's what [TransferItems] is for.
///
/// (They basically just wait until a timer runs out and then transfer the items)
#[derive(Clone, Debug)]
pub struct ExchangeWares {
    /// The [SimulationTimestamp] at which this transaction is supposed to finish.
    pub finishes_at: SimulationTimestamp,

    /// The entity representing our trading partner. That's not always the one we are docked at.
    pub target: TypedEntity,

    /// Further information on which wares are going to be exchanged.
    pub exchange_data: ExchangeWareData,
}
impl ShipTaskData for ExchangeWares {}
impl ExchangeWares {
    pub fn new(target: TypedEntity, exchange_data: ExchangeWareData) -> Self {
        Self {
            finishes_at: SimulationTimestamp::MAX,
            target,
            exchange_data,
        }
    }
}

/// Ships with this task are throwing some of their cargo overboard, which then drifts through space inside a cargo crate.
#[derive(Clone, Debug)]
pub struct DropCargo {
    /// The [SimulationTimestamp] at which it's supposed to leave the ship.
    pub finishes_at: SimulationTimestamp,

    /// Where the ship goes before it does that.
    pub position: SectorPosition,

    pub item_id: ItemId,
    pub amount: u32,
}
impl ShipTaskData for DropCargo {}
impl DropCargo {
    pub fn new(position: SectorPosition, item_id: ItemId, amount: u32) -> Self {
        Self {
            finishes_at: SimulationTimestamp::MAX,
            position,
            item_id,
            amount,
        }
    }
}

/// Ships with this task stay close to another ship, no matter where it goes.
/// They keep doing that until they get something else to do, or until the other ship is gone.
#[derive(Clone, Debug)]
pub struct Follow {
    pub target: ShipEntity,
}
impl ShipTaskData for Follow {}

/// Ships with this task are currently harvesting gas from a gas giant.
#[derive(Clone, Debug)]
pub struct HarvestGas {
    /// The entity of the gas giant from which we are harvesting.
    pub target: CelestialEntity,

    /// The gas which we are collecting
    pub gas: ItemId,

    /// A [SimulationTimestamp] to denote when the next inventory update occurs.
    /// Will be initialized in the OnTaskStarted event.
    pub next_update: Option<SimulationTimestamp>,
}
impl ShipTaskData for HarvestGas {}
impl HarvestGas {
    pub fn new(target: CelestialEntity, gas: ItemId) -> Self {
        Self {
            target,
            gas,
            next_update: None,
        }
    }
}

/// Ships with this task are currently mining ore from an asteroid.
#[derive(Clone, Debug)]
pub struct MineAsteroid {
    /// The Asteroid which we are mining
    pub target: AsteroidEntity,

    /// A [SimulationTimestamp] denoting when our next item transfer with the asteroid is scheduled to happen.
    /// Will be initialized in the OnTaskStarted event.
    pub next_update: Option<SimulationTimestamp>,
}
impl ShipTaskData for MineAsteroid {}
impl MineAsteroid {
    pub fn new(target: AsteroidEntity) -> Self {
        Self {
            target,
            next_update: None,
        }
    }
}

/// Ships with this task are currently moving towards another entity.
#[derive(Clone, Debug)]
pub struct MoveToEntity {
    /// The entity to which we are moving.
    pub target: TypedEntity,

    /// Whether the ship should slow down as it reaches the target, or just zoom past it.
    pub stop_at_target: bool,

    /// In case that we stop at the target, how far from it would be the perfect distance to do so?
    /// 0 would be right on top.
    pub desired_distance_to_target: f32,
}
impl ShipTaskData for MoveToEntity {}

/// Ships with this task are currently moving towards a specific position.
#[derive(Clone, Debug)]
pub struct MoveToPosition {
    /// The position to which we are moving.
    pub sector_position: SectorPosition,
}
impl ShipTaskData for MoveToPosition {}

/// Ships with this task are currently moving towards a specific sector.
#[derive(Clone, Debug)]
pub struct MoveToSector {
    /// The position to which we are moving.
    pub sector: SectorEntity,
}
impl ShipTaskData for MoveToSector {}

/// Ships with this task are repaired by the shipyard they are docked at.
///
/// The materials are taken as soon as it starts. If there aren't enough, only a part of the ship is repaired.
#[derive(Clone, Debug)]
pub struct Repair {
    pub target: StationEntity,
    /// The [SimulationTimestamp] at which the ship is going to be done.
    pub finishes_at: SimulationTimestamp,
    /// How much of the hull is being repaired. Unknown until it starts.
    pub hull_points: u32,
}
impl ShipTaskData for Repair {}
impl Repair {
    pub fn new(target: StationEntity) -> Self {
        Self {
            target,
            finishes_at: SimulationTimestamp::MAX,
            hull_points: 0,
        }
    }
}

/// Intermediate task to reserve a spot inside an [`InteractionQueue`] attached to the [`target`].
///
/// Will always be immediately completed on execution, with two possible results depending on the queue's state:
///  - free: proceeding with the next task in this entity's local [`TaskQueue`]
///  - busy: spawning an [`AwaitingSignal`] Task
#[derive(Clone, Debug)]
pub struct RequestAccess {
    /// The entity we want to access. Should have an [InteractionQueue].
    pub target: TypedEntity,
    /// What do we want to accomplish?
    pub goal: RequestAccessGoal,
}
impl ShipTaskData for RequestAccess {}

/// The kind of Access we want to [RequestAccess] for.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum RequestAccessGoal {
    Docking,
    Undocking,
    PlanetOrbit,
}

/// Ships with this task are handing over the wreck they are [Tugging](crate::components::Tugging) to a station that's going to
/// recycle it. Ships hold on to the wreck for as long as this is somewhere in their queue.
#[derive(Clone, Debug)]
pub struct RecycleWreck {
    pub wreck: WreckEntity,
    pub station: StationEntity,
    /// The [SimulationTimestamp] at which the station takes over.
    pub finishes_at: SimulationTimestamp,
}
impl ShipTaskData for RecycleWreck {}
impl RecycleWreck {
    pub fn new(wreck: WreckEntity, station: StationEntity) -> Self {
        Self {
            wreck,
            station,
            finishes_at: SimulationTimestamp::MAX,
        }
    }
}

/// Ships with this task are attaching a wreck to their tractor beam. Always followed by [RecycleWreck].
#[derive(Clone, Debug)]
pub struct TugWreck {
    pub wreck: WreckEntity,
    /// The [SimulationTimestamp] at which the ship is able to move on.
    pub finishes_at: SimulationTimestamp,
}
impl ShipTaskData for TugWreck {}
impl TugWreck {
    pub fn new(wreck: WreckEntity) -> Self {
        Self {
            wreck,
            finishes_at: SimulationTimestamp::MAX,
        }
    }
}

/// Ships with this task are moving items from their own cargo bay to something right next to them, or the other way around.
/// There's no need to dock for that. Only stations and colonies insist on it, see [ExchangeWares].
#[derive(Clone, Debug)]
pub struct TransferItems {
    /// The [SimulationTimestamp] at which everything is going to be on the other side.
    pub finishes_at: SimulationTimestamp,

    /// Another ship, a construction site, a closed gate, a generator, a cargo crate or a wreck.
    pub target: TypedEntity,

    /// What's transferred, from the point of view of the ship with this task.
    pub exchange_data: ExchangeWareData,
}
impl ShipTaskData for TransferItems {}
impl TransferItems {
    pub fn new(target: TypedEntity, exchange_data: ExchangeWareData) -> Self {
        Self {
            finishes_at: SimulationTimestamp::MAX,
            target,
            exchange_data,
        }
    }
}

/// Ships with this are currently undocking from another entity.
/// They'll move in a straight line away from said entity whilst scaling into existence, after which this task completes.
/// This task cannot be canceled.
#[derive(Clone, Debug)]
pub struct Undock {
    /// The entity we are undocking from.
    pub from: TypedEntity,
    /// The local position from which we are undocking. Will be set once the task has been started.
    pub start_position: Option<Vec2>,
}
impl ShipTaskData for Undock {}

/// Ships with this task are currently using a [Gate].
/// This task cannot be canceled.
#[derive(Clone, Debug)]
pub struct UseGate {
    /// How far along the line connecting the two gates we are.
    pub progress: f32,

    /// The current state of our little journey.
    pub traversal_state: GateTraversalState,

    /// The entity of the Gate we entered
    pub enter_gate: GateEntity,

    /// The sector we are about to enter when finishing this task.
    pub exit_sector: SectorEntity,
}
impl ShipTaskData for UseGate {}

impl UseGate {
    pub fn new(enter_gate: GateEntity, exit_sector: SectorEntity) -> Self {
        Self {
            enter_gate,
            exit_sector,
            progress: 0.0,
            traversal_state: GateTraversalState::default(),
        }
    }
}
