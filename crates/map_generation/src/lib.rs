//! Decides what the map looks like, see `docs/design/map.md`.
//!
//! The entire map is already determined by its [UniverseSeed] and its [MapSettings], no matter how much of it exists by
//! now, or which gates were opened first. So every sector can be created on its own, and we know what to expect before
//! that happens.

mod clusters;
mod free_positions;
mod gates;
mod names;
mod resources;
mod sectors;
mod star_systems;
mod start;

use crate::clusters::Clusters;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use common::types::map_layout::MapLayout;
use common::types::map_settings::MapSettings;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use game_data::{AsteroidManifest, ClusterNames, ItemManifest, PlanetClimateManifest};
use hexx::Hex;

pub use gates::{PlannedGate, goods_to_open_a_gate};
pub use sectors::{SectorKind, SectorSummary};
pub use star_systems::{ORBITS, orbits_in};
pub use start::{StartingArea, StartingMap};

/// Creates new sectors, and everything inside that hasn't been built by anyone.
///
/// What's in there depends on the data files. Adding something to them also changes the sectors which don't exist yet.
pub struct MapGenerator<'a> {
    seed: UniverseSeed,
    settings: &'a MapSettings,
    layout: &'a MapLayout,
    asteroids: &'a AsteroidManifest,
    items: &'a ItemManifest,
    planet_climates: &'a PlanetClimateManifest,
    cluster_names: &'a ClusterNames,
    clusters: Clusters,
    starting_area: StartingArea,
}

/// The map of the universe we are in.
#[derive(SystemParam)]
pub struct CurrentMap<'w> {
    seed: Res<'w, UniverseSeed>,
    settings: Res<'w, MapSettings>,
    resources: MapResources<'w>,
}

impl CurrentMap<'_> {
    pub fn generator(&self) -> MapGenerator<'_> {
        self.resources.generator(*self.seed, &self.settings)
    }
}

/// Everything that's the same for all maps. They don't need to belong to a universe, so it's possible to have a look at them first.
#[derive(SystemParam)]
pub struct MapResources<'w> {
    layout: Res<'w, MapLayout>,
    asteroids: Res<'w, AsteroidManifest>,
    items: Res<'w, ItemManifest>,
    planet_climates: Res<'w, PlanetClimateManifest>,
    cluster_names: Res<'w, ClusterNames>,
}

impl MapResources<'_> {
    pub fn generator<'a>(
        &'a self,
        seed: UniverseSeed,
        settings: &'a MapSettings,
    ) -> MapGenerator<'a> {
        let mut rng = seed.for_sector(Hex::ZERO, RandomNumbersFor::Start);
        let clusters = Clusters::new(seed, settings, &mut rng);
        MapGenerator {
            seed,
            settings,
            layout: &self.layout,
            asteroids: &self.asteroids,
            items: &self.items,
            planet_climates: &self.planet_climates,
            cluster_names: &self.cluster_names,
            starting_area: StartingArea::new(&clusters, &mut rng),
            clusters,
        }
    }
}
