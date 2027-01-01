use crate::ShipSize;
use bevy::math::Vec2;
use serde::Deserialize;

/// A place on the hull of a ship that takes a single module.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ShipSlot {
    pub kind: ShipSlotMount,
    /// Only modules of exactly this size fit in here.
    pub size: ShipSize,
    /// The same coordinates as inside the image of the hull, so `(0, 0)` is the upper left corner.
    /// That's only for the looks, everything else is measured from the center of the ship.
    pub position: Vec2,
}

/// What kind of slot it is, and where it's able to fire at.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ShipSlotMount {
    Weapon {
        /// How many degrees it covers.
        arc: f32,
        /// The center of the arc, clockwise in degrees. Points forward by default.
        #[serde(default)]
        direction: f32,
    },
    /// Fires in all directions.
    Turret,
    /// Not visible from the outside.
    Internal,
}

/// Decides which modules fit in there.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShipSlotKind {
    Weapon,
    Turret,
    Internal,
}

impl From<ShipSlotMount> for ShipSlotKind {
    fn from(value: ShipSlotMount) -> Self {
        match value {
            ShipSlotMount::Weapon { .. } => Self::Weapon,
            ShipSlotMount::Turret => Self::Turret,
            ShipSlotMount::Internal => Self::Internal,
        }
    }
}

impl ShipSlot {
    /// How much space it needs inside the image of the hull.
    #[must_use]
    pub fn radius(&self) -> f32 {
        match self.size {
            ShipSize::S => 1.5,
            ShipSize::M => 2.0,
            ShipSize::L => 2.5,
            ShipSize::XL => 3.5,
        }
    }

    #[must_use]
    pub fn overlaps_with(&self, other: &Self) -> bool {
        self.position.distance(other.position) < self.radius() + other.radius()
    }

    /// Whether it's entirely inside an image of the given size.
    #[must_use]
    pub fn is_inside(&self, image_size: Vec2) -> bool {
        let radius = Vec2::splat(self.radius());
        self.position.cmpge(radius).all() && self.position.cmple(image_size - radius).all()
    }
}
