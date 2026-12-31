use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentCargoCrateId};
use bevy::prelude::Component;

/// Some cargo without a ship around it. It doesn't belong to anybody, so whoever gets there first may take all of it.
///
/// There's always enough space for more, and it disappears once there's nothing left inside.
#[derive(Component)]
#[component(immutable)]
pub struct CargoCrate {
    id: PersistentCargoCrateId,
}

impl CargoCrate {
    pub fn new(id: PersistentCargoCrateId) -> Self {
        Self { id }
    }
}

impl ComponentWithPersistentId<CargoCrate> for CargoCrate {
    #[inline]
    fn id(&self) -> PersistentCargoCrateId {
        self.id
    }
}
