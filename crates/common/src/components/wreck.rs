use crate::session_data::ShipConfigId;
use crate::simulation_time::SimulationTimestamp;
use crate::types::entity_wrappers::{ShipEntity, StationEntity, WreckEntity};
use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentWreckId};
use bevy::prelude::{Component, Entity};
use game_data::{ItemId, RecyclingModuleId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What's left of a destroyed ship. It doesn't belong to anybody, and never disappears on its own.
///
/// Everyone may take the cargo that's still inside, but its parts are only available to those who tug it to a station with a
/// recycling module.
#[derive(Component)]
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

    /// Whatever hasn't been recovered yet.
    pub fn parts(&self) -> &BTreeMap<ItemId, u32> {
        &self.parts
    }

    /// There might be less than that.
    pub fn remove_part(&mut self, item: ItemId, amount: u32) {
        if let Some(x) = self.parts.get_mut(&item) {
            *x = x.saturating_sub(amount);
        }
        self.parts.retain(|_, x| *x > 0);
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

/// The [Wreck] with this is attached to the tractor beam of a recycling module, which pulls it in and then takes it apart right
/// next to the station. Each module only has a single beam, so all the other wrecks have to wait until it's done.
///
/// Nobody else may take it in the meantime, so wrecks never have this and [TuggedBy] at once.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct PulledBy {
    pub station: StationEntity,
    pub module: RecyclingModuleId,
    /// None if it's still on its way, or if the station has no energy cells.
    pub step: Option<RecyclingStep>,
}

/// A few items which are currently being extracted from a wreck. They are part of it until that's done.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct RecyclingStep {
    pub finished_at: SimulationTimestamp,
    /// If there's not enough space for all of them, the rest has to wait and keeps on blocking the module.
    pub items: u32,
}
