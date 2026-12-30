use crate::manifest::ManifestEntry;
use crate::serde_ids::{id_from_name, ids_from_names, optional_id_from_name};
use crate::{Constructable, ConstructableSiteData, ItemId, PlanetClimateId, RecipeId, Tier};
use serde::Deserialize;
use std::fmt::{Display, Formatter};

/// Defines the costs and capabilities of something that can only be built on planets.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanetBuildingData {
    /// User Facing name thingy
    pub name: String,
    #[serde(default)]
    pub category: PlanetBuildingCategory,
    pub kind: PlanetBuildingKind,
    /// What the workers in here need to do their job, on top of what every worker wants. Everything with a recipe needs
    /// some workers, nothing else has any.
    #[serde(default, deserialize_with = "optional_id_from_name")]
    pub utilities: Option<ItemId>,
    /// The climates of all planets where this can be built. It works everywhere if there are none.
    #[serde(default, deserialize_with = "ids_from_names")]
    pub climates: Vec<PlanetClimateId>,
    /// Stuff required to construct this building.
    #[serde(rename = "construction")]
    pub constructable_data: ConstructableSiteData,
}

/// Players find buildings of the same category next to each other. There's no other difference between them.
#[derive(Deserialize, Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlanetBuildingCategory {
    /// Gets something out of the planet that's already there.
    ResourceExtraction,
    #[default]
    Production,
}

impl PlanetBuildingCategory {
    pub const ALL: [Self; 2] = [Self::ResourceExtraction, Self::Production];
}

impl Display for PlanetBuildingCategory {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ResourceExtraction => "Resource Extraction",
            Self::Production => "Production",
        })
    }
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
        /// For the energy cells which are needed to launch.
        #[serde(deserialize_with = "id_from_name")]
        recipe: RecipeId,
    },
    Storage {
        /// The additional storage space provided by this building.
        capacity: u32,
    },
    /// Turns goods into others, or creates them out of thin air.
    Production {
        #[serde(deserialize_with = "id_from_name")]
        recipe: RecipeId,
    },
    /// Only works on planets with this ore. How fast it is depends on their climate.
    Mine {
        #[serde(deserialize_with = "id_from_name")]
        ore: ItemId,
        #[serde(deserialize_with = "id_from_name")]
        recipe: RecipeId,
    },
    /// How fast it is depends on the sunlight.
    SolarPower {
        #[serde(deserialize_with = "id_from_name")]
        recipe: RecipeId,
    },
}

/// Why something can't be built on a planet.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PlanetBuildingError {
    WrongClimate,
    MissingOre,
}

impl Display for PlanetBuildingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongClimate => write!(f, "The building doesn't work on this kind of planet"),
            Self::MissingOre => write!(f, "There's none of this ore on the planet"),
        }
    }
}

impl PlanetBuildingKind {
    /// Whether it provides storage space or room for ships, no matter what else it does.
    pub fn is_extension(&self) -> bool {
        matches!(self, Self::Spaceport { .. } | Self::Storage { .. })
    }

    /// None if it doesn't produce anything.
    pub fn recipe(&self) -> Option<&RecipeId> {
        match self {
            Self::Production { recipe }
            | Self::Mine { recipe, .. }
            | Self::SolarPower { recipe }
            | Self::Spaceport { recipe, .. } => Some(recipe),
            Self::Storage { .. } => None,
        }
    }
}

impl PlanetBuildingData {
    /// Whether this can be built on a planet with this climate and these ores.
    pub fn check(
        &self,
        climate: &PlanetClimateId,
        ores: &[ItemId],
    ) -> Result<(), PlanetBuildingError> {
        if !self.climates.is_empty() && !self.climates.contains(climate) {
            return Err(PlanetBuildingError::WrongClimate);
        }
        match &self.kind {
            PlanetBuildingKind::Mine { ore, .. } if !ores.contains(ore) => {
                Err(PlanetBuildingError::MissingOre)
            }
            _ => Ok(()),
        }
    }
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
