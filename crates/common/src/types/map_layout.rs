use crate::constants;
use bevy::prelude::{Resource, Vec2};
use hexx::{Hex, HexLayout, HexOrientation};

#[derive(Resource)]
pub struct MapLayout {
    pub hex_layout: HexLayout,
    pub hex_edge_vertices: [[Vec2; 2]; 6],
}

impl Default for MapLayout {
    fn default() -> Self {
        let hex_layout = HexLayout {
            orientation: HexOrientation::Pointy,
            scale: Vec2::splat(constants::SECTOR_SIZE),
            ..Default::default()
        };

        let mut outline_layout = hex_layout.clone();
        outline_layout.scale *= constants::SECTOR_AREA_PERCENTAGE;

        MapLayout {
            hex_edge_vertices: outline_layout.all_edge_coordinates(Hex::ZERO),
            hex_layout,
        }
    }
}

impl MapLayout {
    /// Whether a local position is still within the borders of its sector.
    pub fn is_within_sector(&self, local_position: Vec2) -> bool {
        // Coordinates which aren't a number would be rounded to zero
        local_position.is_finite() && self.hex_layout.world_pos_to_hex(local_position) == Hex::ZERO
    }
}
