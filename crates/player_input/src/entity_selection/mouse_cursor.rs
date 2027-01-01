use crate::camera::MainCamera;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Camera, Entity, GlobalTransform, Query, Res, ResMut, Resource, Single, Vec2, Window, With,
};
use common::components::Sector;
use common::constants::BevyResult;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_layout::MapLayout;
use common::types::sector_position::SectorPosition;
use hexx::Hex;
use std::ops::Deref;

/// The Current position of the mouse, in various formats.
#[derive(Resource, Default)]
pub struct MouseCursor {
    /// The cursor position in this window in logical pixels. `None` if the cursor is outside the window area.
    pub screen_space: Option<Vec2>,

    /// The cursor position converted to world space.
    pub world_space: Option<Vec2>,

    /// The cursor position converted into a [SectorPosition].
    pub sector_space: Option<MouseSectorPosition>,
}

impl MouseCursor {
    /// None if that's outside of all sectors.
    pub(crate) fn local_hex_position(&self) -> Option<LocalHexPosition> {
        self.sector_space
            .map(|x| LocalHexPosition::new(x.coordinates, x.sector_position.local_position))
    }
}

/// Component for our [MouseCursor].
/// Contains a [SectorPosition] and the [Hex] associated with that sector to avoid evaluating one of them in other systems.
#[derive(Copy, Clone)]
pub struct MouseSectorPosition {
    /// The [SectorPosition] represented by this instance.
    pub sector_position: SectorPosition,

    /// The [Hex] associated to the [SectorEntity] within [SectorPosition].
    pub coordinates: Hex,
}

/// Updates the [MouseCursor] Resource with new Values for this frame.
pub(crate) fn update_mouse_cursor_position(
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    sectors: SectorsOnMap,
    mut cursor: ResMut<MouseCursor>,
) -> BevyResult {
    if let Some(position) = window.cursor_position() {
        let (camera, transform) = camera.deref();
        let world_pos = camera.viewport_to_world_2d(transform, position);

        cursor.screen_space = Some(position);
        if let Ok(world_pos) = world_pos {
            cursor.world_space = Some(world_pos);
            cursor.sector_space = sectors.at(world_pos);
        } else {
            cursor.world_space = None;
            cursor.sector_space = None;
        }
    } else {
        cursor.screen_space = None;
        cursor.world_space = None;
        cursor.sector_space = None;
    }

    Ok(())
}

/// Knows which sector is where on the map.
#[derive(SystemParam)]
pub(crate) struct SectorsOnMap<'w, 's> {
    layout: Res<'w, MapLayout>,
    sectors: Query<'w, 's, (Entity, &'static Sector)>,
}

impl SectorsOnMap<'_, '_> {
    /// Converts a position in world space to a sector position. None if there is no sector at the position.
    pub fn at(&self, world_position: Vec2) -> Option<MouseSectorPosition> {
        self.sectors.iter().find_map(|(entity, sector)| {
            let local_position = world_position - sector.world_pos;
            let is_inside = self.layout.is_within_sector(sector.size, local_position);
            is_inside.then(|| MouseSectorPosition {
                sector_position: SectorPosition::new(entity.into(), local_position),
                coordinates: sector.coordinate,
            })
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::{ISOLATED_SECTOR, LARGE_SECTOR, Universe};
    use rstest::rstest;
    use test_utils::helpers::{LEFT_SECTOR, RIGHT_SECTOR};

    #[rstest]
    #[case::inside(LEFT_SECTOR, Vec2::new(100.0, 20.0), Some(LEFT_SECTOR))]
    #[case::almost_in_the_next_one(LEFT_SECTOR, Vec2::new(510.0, 0.0), Some(LEFT_SECTOR))]
    #[case::next_one(LEFT_SECTOR, Vec2::new(530.0, 0.0), Some(RIGHT_SECTOR))]
    #[case::next_to_a_normal_one(ISOLATED_SECTOR, Vec2::new(530.0, 0.0), None)]
    #[case::large(LARGE_SECTOR, Vec2::new(530.0, 0.0), Some(LARGE_SECTOR))]
    #[case::center_of_a_covered_hexagon(LARGE_SECTOR, Vec2::new(1035.0, 0.0), Some(LARGE_SECTOR))]
    #[case::next_to_a_large_one(LARGE_SECTOR, Vec2::new(1045.0, 0.0), None)]
    fn players_point_at_sectors_with_any_size(
        #[case] sector: Hex,
        #[case] position: Vec2,
        #[case] expected: Option<Hex>,
    ) {
        let mut universe = Universe::new();
        universe.point_at(sector, position);

        let actual = universe.app.world().resource::<MouseCursor>().sector_space;
        assert_eq!(expected, actual.map(|x| x.coordinates));
        if expected == Some(sector) {
            let actual = actual.unwrap().sector_position;
            assert!(actual.local_position.distance(position) < 0.01);
        }
    }
}
