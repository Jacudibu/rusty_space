use crate::MouseCursor;
use crate::camera::main_camera::MainCamera;
use crate::camera::overview::{self, MapOverview};
use crate::camera::panning::SmoothPanning;
use crate::camera::zooming::SmoothZooming;
use bevy::input::ButtonInput;
use bevy::math::Vec3Swizzles;
use bevy::prelude::{KeyCode, Query, Rect, Res, Single, Vec2, Window, With};
use common::components::Sector;
use common::types::map_layout::MapLayout;

const TOGGLE_KEY: KeyCode = KeyCode::Tab;

/// Every sector has a summary on this level, and there's still enough space for all of it.
const PIXEL_SIZE_IN_OVERVIEW: f32 = 7.5;

/// How much space there is around a sector, compared to its size.
const MARGIN: f32 = 1.1;

/// Zooms in on the sector below the mouse if it's far away, and out to the overview otherwise.
pub fn toggle_overview(
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window>,
    cursor: Res<MouseCursor>,
    layout: Res<MapLayout>,
    sectors: Query<&Sector>,
    camera: Single<(&mut SmoothPanning, &mut SmoothZooming), With<MainCamera>>,
) {
    // That's how players switch to another window
    let is_alt_pressed = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if !keys.just_pressed(TOGGLE_KEY) || is_alt_pressed {
        return;
    }

    let (mut panning, mut zooming) = camera.into_inner();
    // It might still be on its way there, so its current position doesn't matter
    if !MapOverview::new(zooming.target()).hides_details() {
        // Whatever is below the mouse stays there, so pressing it again leads back to the same sector
        zooming.zoom_to(PIXEL_SIZE_IN_OVERVIEW);
        return;
    }

    let mouse = cursor.world_space.unwrap_or(panning.target.xy());
    let below_mouse = (cursor.sector_space)
        .and_then(|x| sectors.get(x.sector_position.sector.into()).ok())
        .or_else(|| {
            let distance = |x: &Sector| x.world_pos.distance_squared(mouse);
            (sectors.iter()).min_by(|a, b| distance(a).total_cmp(&distance(b)))
        });
    if let Some(sector) = below_mouse {
        panning.target = sector.world_pos.extend(panning.target.z);
        zooming.zoom_to_center(pixel_size_for(sector, &layout, window.size()));
    }
}

/// The entire sector is visible, unless the window is so small that there wouldn't be any details.
fn pixel_size_for(sector: &Sector, layout: &MapLayout, window: Vec2) -> f32 {
    let corners = layout.edges_of(sector.size).map(|[corner, _]| corner);
    let area = corners
        .into_iter()
        .fold(Rect::EMPTY, |area, x| area.union_point(x));
    let pixel_size = area.size() * MARGIN / window.max(Vec2::ONE);
    pixel_size.max_element().min(overview::START)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::ecs::system::RunSystemOnce;
    use hexx::Hex;
    use rstest::rstest;

    /// # Returns
    /// Where the camera is going to, and how large a pixel is going to be.
    fn press_tab_and(universe: &mut Universe, others: &[KeyCode]) -> (Vec2, f32) {
        let world = universe.app.world_mut();
        // The mouse would be wherever this window says if it was always there
        let window = world.spawn(Window::default()).id();
        let mut keys = ButtonInput::<KeyCode>::default();
        for key in others.iter().chain([&TOGGLE_KEY]) {
            keys.press(*key);
        }
        world.insert_resource(keys);
        world.run_system_once(toggle_overview).unwrap();
        world.insert_resource(ButtonInput::<KeyCode>::default());
        world.despawn(window);

        let camera = single::<MainCamera>(&mut universe.app);
        let position = get::<SmoothPanning>(&universe.app, camera).target.xy();
        let pixel_size = get::<SmoothZooming>(&universe.app, camera).target();
        (position, pixel_size)
    }

    fn press_tab(universe: &mut Universe) -> (Vec2, f32) {
        press_tab_and(universe, &[])
    }

    #[rstest]
    #[case::normal(RIGHT_SECTOR)]
    #[case::large(LARGE_SECTOR)]
    fn tab_switches_between_a_sector_and_the_overview(#[case] coordinate: Hex) {
        let mut universe = Universe::new();
        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        let (_, pixel_size) = press_tab(&mut universe);
        let overview = MapOverview::new(pixel_size);
        assert_eq!(1.0, overview.visibility_of_sectors());

        // It doesn't matter where exactly the mouse is
        universe.point_at(coordinate, Vec2::new(200.0, -150.0));
        let (position, pixel_size) = press_tab(&mut universe);
        let sector = find_sector(&mut universe.app, coordinate);
        let center = universe.center_of(sector);
        assert!(position.distance(center) < 0.01, "{position} != {center}");
        assert!(!MapOverview::new(pixel_size).is_visible());

        let (_, pixel_size) = press_tab(&mut universe);
        assert!(MapOverview::new(pixel_size).hides_details());
    }

    #[test]
    fn the_closest_sector_is_used_outside_of_all_sectors() {
        let mut universe = Universe::new();
        press_tab(&mut universe);
        universe.point_at(ISOLATED_SECTOR, Vec2::new(530.0, 0.0));
        let (position, _) = press_tab(&mut universe);
        let sector = find_sector(&mut universe.app, ISOLATED_SECTOR);
        assert!(position.distance(universe.center_of(sector)) < 0.01);
    }

    #[test]
    fn switching_to_another_window_does_not_move_the_camera() {
        let mut universe = Universe::new();
        let (_, pixel_size) = press_tab_and(&mut universe, &[KeyCode::AltLeft]);
        assert_eq!(1.0, pixel_size);
    }

    #[rstest]
    #[case::wide(Vec2::new(2560.0, 1080.0))]
    #[case::high(Vec2::new(800.0, 1200.0))]
    #[case::tiny(Vec2::new(100.0, 100.0))]
    fn the_entire_sector_fits_into_the_window(#[case] window: Vec2) {
        let mut universe = Universe::new();
        let sector = find_sector(&mut universe.app, LEFT_SECTOR);
        let sector = get::<Sector>(&universe.app, sector);
        let layout = universe.app.world().resource::<MapLayout>();
        let pixel_size = pixel_size_for(sector, layout, window);
        assert!(!MapOverview::new(pixel_size).is_visible());
        if pixel_size < overview::START {
            let visible = window * pixel_size / 2.0;
            for [corner, _] in layout.edges_of(sector.size) {
                assert!(corner.abs().cmplt(visible).all());
            }
        }
    }
}
