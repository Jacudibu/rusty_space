use crate::manifest::ManifestEntry;
use crate::{Milliseconds, RecipeElement, ShipSize};
use serde::Deserialize;
use std::path::PathBuf;

/// Defines the base of a ship.
#[derive(Deserialize)]
pub struct ShipHullData {
    /// User Facing name thingy
    pub name: String,

    /// The size class of this ship.
    pub ship_size: ShipSize,

    /// How many items fit into this ship by default.
    pub inventory_size: u32,

    /// Base values for the general maneuverability of this ship hull.
    pub maneuverability: ShipManeuverability,

    /// The amount of weapons which can be fitted onto this hull.
    pub weapon_slots: u8,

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
pub struct ShipManeuverability {
    pub max_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,

    pub max_angular_speed: f32,
    pub angular_acceleration: f32,
}
