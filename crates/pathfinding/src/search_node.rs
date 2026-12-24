use crate::gate_network::GatePair;
use common::constants;
use common::types::entity_wrappers::SectorEntity;
use common::types::persistent_entity_id::PersistentGateId;
use hexx::Hex;
use std::cmp::Ordering;

pub struct SearchNode {
    pub sector: SectorEntity,
    pub gate_pair: GatePair,
    pub cost: u32,
    /// The coordinates of the sectors which are connected by the gate pair.
    /// Entities are different every time a universe is loaded, so they can't be used to choose between equally good paths.
    pub coordinates: (Hex, Hex),
    /// There might be more than one gate that connects these sectors.
    pub gate_id: PersistentGateId,
}

/// How many units of distance a ship could have travelled in the time it takes to pass through a gate.
// TODO: Remove this constant and use something in relation to ship speed instead.
//       Slow ships should be more inclined to use gates, whereas super fast ships might prefer skipping a gate.
pub const GATE_COST: u32 = (constants::SECTOR_SIZE * 0.5) as u32;

impl Eq for SearchNode {}

impl PartialEq for SearchNode {
    fn eq(&self, other: &Self) -> bool {
        self.sector == other.sector && self.gate_pair == other.gate_pair
    }
}

impl PartialOrd for SearchNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SearchNode {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |x: &Self| {
            let (from, to) = x.coordinates;
            (x.cost, to.x, to.y, from.x, from.y, x.gate_id)
        };

        // Since we use this in a binary heap, everything needs to be inverted
        key(other).cmp(&key(self))
    }
}
