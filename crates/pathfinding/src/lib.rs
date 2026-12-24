mod a_star;
mod distances;
mod gate_network;
mod path_element;
mod search_node;
pub mod surrounding_sector_search;

use bevy::prelude::Vec2;
use common::types::entity_wrappers::SectorEntity;
pub use distances::{Distances, DistancesPlugin, Location};
pub use gate_network::{GateNetwork, GatePair};
pub use path_element::PathElement;

/// Returns the fastest gate-path between `from` and `to`.
#[must_use]
pub fn find_path(
    network: &GateNetwork,
    from: SectorEntity,
    from_position: Vec2,
    to: SectorEntity,
    to_position: Option<Vec2>,
) -> Option<Vec<PathElement>> {
    a_star::a_star(network, from, from_position, to, to_position)
}
