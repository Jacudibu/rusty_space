use crate::session_data::FleetId;
use crate::simulation_time::SimulationTimestamp;
use crate::types::persistent_entity_id::{ComponentWithPersistentId, PersistentEvilGateId};
use bevy::prelude::Component;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// Armed ships come out of it all the time, and they are at war with everybody else. Nobody knows where it leads to, and
/// ships can't enter it.
///
/// All of them have the same [Owner](crate::components::Owner), which is a faction that doesn't exist until somebody
/// places the first one. Only meant for development.
#[derive(Component)]
pub struct EvilGate {
    id: PersistentEvilGateId,
    pub settings: EvilGateSettings,
    /// When the latest ship has arrived. Until there's one, that's when the gate was placed.
    pub last_spawn: SimulationTimestamp,
    /// Everyone who was sent to attack others right away. That fleet is gone as soon as all of its ships are.
    pub raiders: Option<FleetId>,
}

impl EvilGate {
    pub fn new(
        id: PersistentEvilGateId,
        settings: EvilGateSettings,
        last_spawn: SimulationTimestamp,
        raiders: Option<FleetId>,
    ) -> Self {
        Self {
            id,
            settings,
            last_spawn,
            raiders,
        }
    }

    pub fn next_spawn(&self) -> SimulationTimestamp {
        self.last_spawn + u64::from(self.settings.spawn_interval) * 1000
    }
}

impl ComponentWithPersistentId<EvilGate> for EvilGate {
    #[inline]
    fn id(&self) -> PersistentEvilGateId {
        self.id
    }
}

/// Everything about an [EvilGate] that can be changed at any time.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EvilGateSettings {
    /// How many seconds it takes until the next ship arrives. Has to be [valid](Self::is_valid).
    pub spawn_interval: u32,
    pub behavior: EvilGateBehavior,
}

/// What new ships are going to do. Those which already exist don't care if this changes.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EvilGateBehavior {
    /// Stay in the sector of the gate, and attack everyone who gets there.
    Defend,
    /// Attack the closest sector that belongs to somebody else, and then the next one.
    Attack,
}

impl EvilGateSettings {
    /// In seconds.
    pub const SPAWN_INTERVALS: RangeInclusive<u32> = 1..=3600;

    #[must_use]
    pub fn is_valid(&self) -> bool {
        Self::SPAWN_INTERVALS.contains(&self.spawn_interval)
    }
}

impl Default for EvilGateSettings {
    fn default() -> Self {
        Self {
            spawn_interval: 30,
            behavior: EvilGateBehavior::Defend,
        }
    }
}
