use crate::manifest::ManifestEntry;
use crate::{Constructable, ConstructableSiteData, Tier};
use serde::Deserialize;

/// Defines the costs and capabilities of something that can only be built on planets.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanetBuildingData {
    /// User Facing name thingy
    pub name: String,
    pub kind: PlanetBuildingKind,
    /// Stuff required to construct this building.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

/// What a building does.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum PlanetBuildingKind {
    /// Ships land here instead of at a docking bay.
    Spaceport {
        /// How many additional ships may be docked at once.
        ship_capacity: u32,
        /// How many additional ships may dock or undock at the same time.
        simultaneous_interactions: u32,
        /// The additional storage space provided by this building.
        capacity: u32,
    },
}

impl ManifestEntry for PlanetBuildingData {
    const DIRECTORY: &'static str = "planet_buildings";
}

impl Constructable for PlanetBuildingData {
    fn name(&self) -> &str {
        &self.name
    }

    /// There's only one version of every building.
    fn tier(&self) -> Option<Tier> {
        None
    }

    fn get_constructable_data(&self) -> &ConstructableSiteData {
        &self.constructable_data
    }
}
