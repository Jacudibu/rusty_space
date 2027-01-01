use crate::camera::main_camera::MainCamera;
use crate::camera::panning::SmoothPanning;
use crate::{EntityIsSelected, InSelectedFleet};
use bevy::input::ButtonInput;
use bevy::math::Vec3Swizzles;
use bevy::prelude::{Entity, GlobalTransform, KeyCode, Or, Query, Rect, Res, Single, With};
use common::components::IsDocked;

/// Moves the camera to whatever is selected, but doesn't follow it. If that's more than one thing, it ends up in between all of them.
#[allow(clippy::type_complexity)]
pub fn move_camera_to_selection(
    keys: Res<ButtonInput<KeyCode>>,
    selected: Query<
        (Entity, Option<&IsDocked>),
        Or<(With<EntityIsSelected>, With<InSelectedFleet>)>,
    >,
    transforms: Query<&GlobalTransform>,
    mut camera: Single<&mut SmoothPanning, With<MainCamera>>,
) {
    if !keys.just_pressed(KeyCode::KeyC) {
        return;
    }

    let area = selected
        .iter()
        .filter_map(|(entity, docked)| {
            // Docked ships stay where they've docked, even if their station has moved since then
            let visible_entity = docked.map_or(entity, |x| x.at.into());
            let position = transforms.get(visible_entity).ok()?.translation().xy();
            Some(Rect::from_corners(position, position))
        })
        .reduce(|a, b| a.union(b));
    if let Some(area) = area {
        camera.target = area.center().extend(camera.target.z);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::math::Vec2;
    use common::types::entity_wrappers::StationEntity;
    use rstest::rstest;

    /// Everything is inside the left sector, and nothing is selected.
    fn create_universe() -> Universe {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        for x in [ship, other_ship, universe.other_ship] {
            universe.deselect(x);
        }
        universe.show(ship, Vec2::new(100.0, 0.0), 1.0);
        universe.show(other_ship, Vec2::new(200.0, 50.0), 1.0);
        universe.show(universe.other_ship, Vec2::new(-300.0, 250.0), 1.0);
        universe
    }

    /// # Returns
    /// Where the camera is going to, relative to the center of the left sector.
    fn press_key(universe: &mut Universe) -> Vec2 {
        universe.app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyC,
            logical_key: Key::Character("c".into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        universe.app.update();

        let sector = find_sector(&mut universe.app, LEFT_SECTOR);
        let camera = single::<MainCamera>(&mut universe.app);
        let target = get::<SmoothPanning>(&universe.app, camera).target;
        assert_eq!(0.0, target.z);
        target.xy() - universe.center_of(sector)
    }

    #[rstest]
    #[case::one(&[0], Vec2::new(100.0, 0.0))]
    #[case::two(&[0, 1], Vec2::new(150.0, 25.0))]
    #[case::two_next_to_each_other_and_one_far_away(&[0, 1, 2], Vec2::new(-50.0, 125.0))]
    fn the_camera_moves_to_the_selection(#[case] selected: &[usize], #[case] expected: Vec2) {
        let mut universe = create_universe();
        let ships = [universe.ships[0], universe.ships[1], universe.other_ship];
        for x in selected {
            universe.select(ships[*x]);
        }
        let position = press_key(&mut universe);
        assert!(position.distance(expected) < 0.01, "{position}");
    }

    #[test]
    fn nothing_happens_without_a_selection() {
        let mut universe = create_universe();
        let camera = single::<MainCamera>(&mut universe.app);
        let target = Vec2::splat(123.0).extend(0.0);
        let mut camera = universe.app.world_mut().entity_mut(camera);
        camera.get_mut::<SmoothPanning>().unwrap().target = target;

        press_key(&mut universe);
        let camera = single::<MainCamera>(&mut universe.app);
        assert_eq!(target, get::<SmoothPanning>(&universe.app, camera).target);
    }

    #[test]
    fn docked_ships_are_wherever_their_station_is() {
        let mut universe = create_universe();
        let ship = universe.ships[0];
        let station = find_by_name(&mut universe.app, "Station");
        universe.show(station, Vec2::new(0.0, 300.0), 1.0);
        let docked = IsDocked::new(StationEntity::from(station).into());
        universe.app.world_mut().entity_mut(ship).insert(docked);

        universe.select(ship);
        let position = press_key(&mut universe);
        assert!(position.distance(Vec2::new(0.0, 300.0)) < 0.01);
    }
}
