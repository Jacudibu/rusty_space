use crate::simulation_time::SimulationTimestamp;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Component;
use std::collections::BTreeSet;

/// Left behind by an ancient civilization that nobody understands. There's exactly one of these in every sector,
/// which is why it's identified by the coordinate of its sector.
///
/// Whoever supplies it with energy cells owns the sector. The generator and its sector always have the same
/// [Owner](crate::components::Owner), and neither of them has one for as long as the generator is dormant.
#[derive(Component)]
pub struct Generator {
    /// Whatever is left of the current energy cell is used up by then, and it needs the next one.
    /// That's in the past for generators which have been dormant for a while.
    pub cell_lasts_until: SimulationTimestamp,

    /// All factions whose traders deliver energy cells to this generator on their own.
    /// While it's running, that's either its owner or nobody. Anyone may be in here while it's dormant.
    pub suppliers: BTreeSet<PersistentFactionId>,
}
