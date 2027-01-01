use crate::test_universe::coordinates::{
    BOTTOM_LEFT, CENTER, LEFT, RIGHT, TOP_RIGHT, TOP_RIGHT_TOP_RIGHT,
};
use bevy::prelude::Vec2;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::MapSettings;
use common::types::polar_coordinates::PolarCoordinates;
use map_generation::{GateDistance, ORBITS};
use persistence::data::GatePairSaveData;
use universe_builder::gate_builder::GatePairBuilder;

pub fn create_test_data() -> Vec<GatePairSaveData> {
    let mut result = GatePairBuilder::default();
    result.add(
        LocalHexPosition::new(CENTER, Vec2::new(250.0, 0.0)),
        LocalHexPosition::from_polar(RIGHT, PolarCoordinates::new(ORBITS[1], 180.0)),
    );
    result.add(
        LocalHexPosition::from_polar(RIGHT, PolarCoordinates::new(ORBITS[2], 90.0)),
        LocalHexPosition::new(TOP_RIGHT, Vec2::new(200.0, -160.0)),
    );
    result.add(
        LocalHexPosition::new(TOP_RIGHT, Vec2::new(200.0, 150.0)),
        LocalHexPosition::new(TOP_RIGHT_TOP_RIGHT, Vec2::new(-200.0, -160.0)),
    );
    result.add(
        LocalHexPosition::new(CENTER, Vec2::new(-150.0, -150.0)),
        LocalHexPosition::new(BOTTOM_LEFT, Vec2::new(200.0, 130.0)),
    );

    result.add_closed(
        LocalHexPosition::new(CENTER, Vec2::new(-300.0, -20.0)),
        LocalHexPosition::from_polar(LEFT, PolarCoordinates::new(ORBITS[2], 0.0)),
        GateDistance::FirstSector.goods(&MapSettings::default()),
    );

    result.build().data
}
