use crate::types::map_layout::MapLayout;
use crate::types::map_position::MapPosition;
use crate::types::sector_size::SectorSize;
use bevy::math::Vec2;
use bevy::prelude::Component;
use hexx::Hex;

/// Main Component for Sector Entities.
///
/// Everything inside a sector can be found through its [SectorContents](crate::components::SectorContents).
#[derive(Component)]
#[component(immutable)]
pub struct Sector {
    /// There's never more than one sector with these coordinates. They don't say where it is, that's what the position is for.
    pub coordinate: Hex,
    pub position: MapPosition,
    /// Where the center of this sector is in global space, based on its position. This is only required to display
    /// something, and for everything that happens in between two sectors.
    pub world_pos: Vec2,
    pub size: SectorSize,
}

impl Sector {
    pub fn new(
        coordinate: Hex,
        position: MapPosition,
        size: SectorSize,
        map_layout: &MapLayout,
    ) -> Self {
        Sector {
            coordinate,
            position,
            world_pos: map_layout.to_global_position(position),
            size,
        }
    }
    /// Turns positions relative to this sector into positions relative to the other one if it's added to them.
    #[inline]
    pub fn offset_from(&self, other: &Sector) -> Vec2 {
        self.world_pos - other.world_pos
    }
}
