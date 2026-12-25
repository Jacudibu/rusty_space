mod dijkstra;
mod distances;
mod gate_network;
mod path_element;
mod search_node;
pub mod surrounding_sector_search;

use bevy::prelude::Vec2;
use common::types::entity_wrappers::SectorEntity;
use common::types::sector_position::SectorPosition;
pub use distances::{Distances, DistancesPlugin};
pub use gate_network::{GateNetwork, GatePair};
pub use path_element::PathElement;

/// Returns the fastest gate-path between `from` and `to`.
///
/// `to_position` is the local position within the target sector. Doesn't matter where we arrive if there is none.
#[must_use]
pub fn find_path(
    network: &GateNetwork,
    from: SectorPosition,
    to: SectorEntity,
    to_position: Option<Vec2>,
) -> Option<Vec<PathElement>> {
    dijkstra::dijkstra(network, from, to, to_position)
}
