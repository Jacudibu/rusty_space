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
    /// Where the center of this sector is in global space. This is only required to display something, and for
    /// everything that happens in between two sectors.
    pub world_pos: Vec2,
}

impl Sector {
    pub fn new(coordinate: Hex, world_pos: Vec2) -> Self {
        Sector {
            coordinate,
            world_pos,
        }
    }
    /// Turns positions relative to this sector into positions relative to the other one if it's added to them.
    #[inline]
    pub fn offset_from(&self, other: &Sector) -> Vec2 {
        self.world_pos - other.world_pos
    }
}
