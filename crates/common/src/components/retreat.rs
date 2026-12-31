use crate::simulation_time::{SimulationTime, SimulationTimestamp};
use crate::types::sector_position::SectorPosition;
use bevy::prelude::Component;

/// The ship takes care of itself before it does anything else: warships get repairs and ammunition, everyone else hides from
/// their enemies until it's safe.
///
/// Doesn't have any influence on its role. Whatever it usually does continues once this is over, or as soon as its owner
/// tells it to do something else.
#[derive(Component, Clone, Debug)]
pub struct Retreat {
    /// Where the ship was before that. Those who don't have any work to do return to this position.
    pub from: SectorPosition,
    /// When the ship is going to decide what to do next, as long as it's idle.
    pub next_update: SimulationTimestamp,
    /// Whether the ship gets everything it's missing, even if it could go on without that. Its fleet waits for it.
    pub is_complete_resupply: bool,
}

impl Retreat {
    /// The ship has probably just cancelled something, which is cleaned up at the end of this tick.
    /// It's too early to make any new plans before that.
    #[must_use]
    pub fn start(from: SectorPosition, simulation_time: &SimulationTime) -> Self {
        Self {
            from,
            next_update: simulation_time.now().add_milliseconds(1),
            is_complete_resupply: false,
        }
    }
}
