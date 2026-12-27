//! Decides what the map looks like, see `docs/design/map.md`.
//!
//! The entire map is already determined by its [UniverseSeed], no matter how much of it exists by now, or which gates were
//! opened first. So every sector can be created on its own, and we know what to expect before that happens.

mod gates;
mod resources;
mod sectors;
mod star_systems;
mod start;

use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use common::types::map_layout::MapLayout;
use common::types::universe_seed::UniverseSeed;
use game_data::{AsteroidManifest, ItemManifest};

pub use gates::PlannedGate;
pub use sectors::SectorKind;
pub use star_systems::ORBITS;
pub use start::{StartingArea, StartingMap};

/// Creates new sectors, and everything inside that hasn't been built by anyone.
///
/// What's in there depends on the data files. Adding something to them also changes the sectors which don't exist yet.
#[derive(SystemParam)]
pub struct MapGenerator<'w> {
    seed: Res<'w, UniverseSeed>,
    layout: Res<'w, MapLayout>,
    asteroids: Res<'w, AsteroidManifest>,
    items: Res<'w, ItemManifest>,
}
