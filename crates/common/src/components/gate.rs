use crate::types::entity_wrappers::GateEntity;
use crate::types::map_position::MapPosition;
use crate::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentGateId, TypedPersistentEntityId,
};
use bevy::prelude::{Component, CubicCurve, Vec2};
use hexx::Hex;

/// A component for Entities which act as gates, allowing ships to transition in between sectors.
///
/// It either has a [GateExit], or it's an [UnexploredGate].
#[derive(Component)]
#[component(immutable)]
pub struct Gate {
    id: PersistentGateId,
}

impl ComponentWithPersistentId<Gate> for Gate {
    #[inline]
    fn id(&self) -> TypedPersistentEntityId<Gate> {
        self.id
    }
}

impl Gate {
    #[inline]
    pub fn new(id: PersistentGateId) -> Self {
        Self { id }
    }
}

/// Where ships end up after entering a [Gate]. That one might still be [closed](crate::components::ClosedGate).
#[derive(Component)]
pub struct GateExit {
    gate: GateEntity,
    /// The curve ships will use for their sector transition after entering this gate.
    /// It's relative to the sector of the [exit](Self::gate), just like the positions of all ships travelling along it.
    pub transit_curve: CubicCurve<Vec2>,
}

impl GateExit {
    #[inline]
    pub fn new(gate: GateEntity, transit_curve: CubicCurve<Vec2>) -> Self {
        Self {
            gate,
            transit_curve,
        }
    }

    /// The gate on the other side.
    #[inline]
    pub fn gate(&self) -> GateEntity {
        self.gate
    }
}

/// Nobody has ever been on the other side of this [Gate], so there's no sector yet. It's going to be created as soon as
/// somebody opens the gate, which has to be [closed](crate::components::ClosedGate) until then.
#[derive(Component)]
#[component(immutable)]
pub struct UnexploredGate {
    pub leads_to: Hex,
    /// What that sector is going to be called.
    pub leads_to_name: String,
    /// Where the center of that sector is going to be.
    pub leads_to_position: MapPosition,
}
