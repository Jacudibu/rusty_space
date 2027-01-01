use crate::session_data::ShipConfigId;
use crate::types::entity_wrappers::{ShipEntity, StationEntity, WreckEntity};
use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentWreckId};
use bevy::prelude::{Component, Entity};
use game_data::ItemId;
use std::collections::BTreeMap;

/// What's left of a destroyed ship. It doesn't belong to anybody, and never disappears on its own.
///
/// Everyone may take the cargo that's still inside, but its parts are only available to those who tug it to a station with a
/// recycling module.
#[derive(Component)]
#[component(immutable)]
pub struct Wreck {
    id: PersistentWreckId,
    /// What kind of ship it used to be.
    config_id: ShipConfigId,
    /// What a station is able to recover from the ship itself.
    parts: BTreeMap<ItemId, u32>,
}

impl Wreck {
    pub fn new(
        id: PersistentWreckId,
        config_id: ShipConfigId,
        parts: BTreeMap<ItemId, u32>,
    ) -> Self {
        Self {
            id,
            config_id,
            parts,
        }
    }

    pub fn config_id(&self) -> ShipConfigId {
        self.config_id
    }

    pub fn parts(&self) -> &BTreeMap<ItemId, u32> {
        &self.parts
    }
}

impl ComponentWithPersistentId<Wreck> for Wreck {
    #[inline]
    fn id(&self) -> PersistentWreckId {
        self.id
    }
}

/// The [Wreck] with this is attached to the tractor beam of a ship, and follows it wherever it goes.
///
/// This is a [Bevy relationship](bevy::ecs::relationship), so the ship always has a matching [Tugging] component. Every ship
/// only has a single wreck, and it lets go of the previous one if it takes another.
#[derive(Component)]
#[component(immutable)]
#[relationship(relationship_target = Tugging)]
pub struct TuggedBy(Entity);

impl TuggedBy {
    pub fn new(ship: ShipEntity) -> Self {
        Self(ship.into())
    }

    pub fn ship(&self) -> ShipEntity {
        self.0.into()
    }
}

/// The wreck that's currently attached to the tractor beam of this ship. Managed by Bevy, see [TuggedBy].
#[derive(Component)]
#[relationship_target(relationship = TuggedBy)]
pub struct Tugging(Entity);

impl Tugging {
    pub fn wreck(&self) -> WreckEntity {
        self.0.into()
    }
}

/// The [Wreck] with this is on its way to a station, which has its own tractor beam and is going to recycle it.
/// Nobody else may take it in the meantime, so wrecks never have this and [TuggedBy] at once.
#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct PulledBy {
    pub station: StationEntity,
}
