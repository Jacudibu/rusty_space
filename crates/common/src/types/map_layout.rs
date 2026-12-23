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
