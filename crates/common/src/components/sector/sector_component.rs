use bevy::math::Vec2;
use bevy::prelude::Component;
use hexx::Hex;

/// Main Component for Sector Entities.
///
/// Everything inside a sector can be found through its [SectorContents](crate::components::SectorContents).
#[derive(Component)]
#[component(immutable)]
pub struct Sector {
    pub coordinate: Hex,
    pub world_pos: Vec2,
}

impl Sector {
    pub fn new(coordinate: Hex, world_pos: Vec2) -> Self {
        Sector {
            coordinate,
            world_pos,
        }
    }
}
