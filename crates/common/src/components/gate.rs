use crate::types::entity_wrappers::GateEntity;
use crate::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentGateId, TypedPersistentEntityId,
};
use bevy::prelude::{Component, CubicCurve, Vec2};

/// A component for Entities which act as gates, allowing ships to transition in between sectors.
#[derive(Component)]
pub struct Gate {
    id: PersistentGateId,
    exit: GateEntity,
    /// The curve ships will use for their sector transition after entering this gate.
    /// It's relative to the sector of the [exit](Self::exit), just like the positions of all ships travelling along it.
    pub transit_curve: CubicCurve<Vec2>,
}

impl ComponentWithPersistentId<Gate> for Gate {
    #[inline]
    fn id(&self) -> TypedPersistentEntityId<Gate> {
        self.id
    }
}

impl Gate {
    #[inline]
    pub fn new(id: PersistentGateId, exit: GateEntity, transit_curve: CubicCurve<Vec2>) -> Self {
        Self {
            id,
            exit,
            transit_curve,
        }
    }

    /// The gate on the other side, which is where ships end up after entering this one.
    #[inline]
    pub fn exit(&self) -> GateEntity {
        self.exit
    }
}
