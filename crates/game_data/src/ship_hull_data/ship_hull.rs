use crate::manifest::ManifestEntry;
use crate::{Milliseconds, RecipeElement, ShipSize, ShipSlot};
use serde::Deserialize;
use std::path::PathBuf;

/// Defines the base of a ship.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipHullData {
    /// User Facing name thingy
    pub name: String,

    /// The size class of this ship.
    pub ship_size: ShipSize,

    /// How many items fit into this ship by default.
    pub inventory_size: u32,

    /// How much damage it's able to take, without any modules.
    pub hull_points: u32,

    /// Every module adds to this, which makes the ship slower.
    pub weight: u32,

    /// What it's capable of as long as there aren't any modules.
    pub maneuverability: ShipManeuverability,

    /// Templates remember which module is in the first slot, in the second one, and so on. So new ones belong at the end.
    pub slots: Vec<ShipSlot>,

    /// Bill of materials required to build this, without modules.
    pub required_materials: Vec<RecipeElement>,

    /// How long this hull takes to build.
    pub build_time: Milliseconds,

    /// The path of the image inside the assets folder.
    pub sprite: PathBuf,
}

impl ManifestEntry for ShipHullData {
    const DIRECTORY: &'static str = "ship_hulls";
}

/// Base values for the engine strength of a ship hull.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipManeuverability {
    pub max_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,

    pub max_angular_speed: f32,
    pub angular_acceleration: f32,
}
