use crate::manifest::ManifestEntry;
use crate::ship_hull_data::raw_ship_hull::{RawShipHullData, ShipManeuverability};
use crate::{Id, Milliseconds, RecipeElement, ShipHullId, ShipSize};
use std::path::PathBuf;

/// Defines the base of a ship.
pub struct ShipHullData {
    /// Unique ID to differentiate between recipes
    pub id: ShipHullId,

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
    const FILE_NAME: &'static str = "ship_hulls.ron";
    type Raw = RawShipHullData;

    fn id(&self) -> Id<Self> {
        self.id
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl From<RawShipHullData> for ShipHullData {
    fn from(raw: RawShipHullData) -> Self {
        Self {
            id: ShipHullId::from_name(&raw.name),
            name: raw.name,
            ship_size: raw.ship_size,
            inventory_size: raw.inventory_size,
            maneuverability: raw.maneuverability,
            weapon_slots: raw.weapon_slots,
            required_materials: raw.required_materials,
            build_time: raw.build_time,
            sprite: raw.sprite,
        }
    }
}
