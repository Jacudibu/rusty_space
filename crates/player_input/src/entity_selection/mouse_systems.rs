use crate::camera::MainCamera;
use crate::caught_clicks::CaughtClicks;
use crate::entity_selection::DOUBLE_CLICK_TIME;
use crate::entity_selection::components::EntityIsSelected;
use crate::entity_selection::mouse_cursor::MouseCursor;
use crate::entity_selection::mouse_interaction::{LastMouseInteraction, MouseInteraction};
use crate::entity_selection::selectables::{ClickableRadius, Selectables};
use crate::entity_selection::selection::Selection;
use crate::{ConstructionMode, OpenedSelectionMenu, SelectionMenu};
use bevy::input::ButtonState;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::{
    Camera, Commands, Entity, GlobalTransform, InheritedVisibility, MessageReader, MouseButton,
    Projection, Query, Real, Res, ResMut, Single, State, Time, Vec3, With, Without,
};
use common::components::SelectableEntity;
use common::constants::BevyResult;
use common::geometry;
use std::ops::Deref;

#[allow(clippy::too_many_arguments)]
pub(crate) fn process_mouse_clicks(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mouse_cursor: Res<MouseCursor>,
    existing_mouse_interaction: Option<Res<MouseInteraction>>,
    last_mouse_interaction: Option<Res<LastMouseInteraction>>,
    mut mouse_button_messages: MessageReader<MouseButtonInput>,
    selectables: Selectables,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut selection: Selection,
    caught_clicks: Res<CaughtClicks>,
    construction_mode: Res<State<ConstructionMode>>,
    mut selection_menu: ResMut<SelectionMenu>,
) -> BevyResult {
    for event in mouse_button_messages.read() {
        if event.button != MouseButton::Left {
            continue;
        }

        let Some(cursor_world_pos) = mouse_cursor.world_space else {
            continue;
        };

        match event.state {
            ButtonState::Pressed => {
                if caught_clicks.contains(MouseButton::Left) {
                    // Nothing gets deselected whilst dragging waypoints around, or using one of the windows
                    continue;
                }

                selection.clear();

                let below = selectables.below(cursor_world_pos);
                let is_double_click = is_double_click(&time, &last_mouse_interaction);
                let is_placing_station = construction_mode.get() == &ConstructionMode::On;
                let candidates = match is_double_click || is_placing_station {
                    true => Vec::new(),
                    false => below.iter().map(|(entity, _)| *entity).collect(),
                };
                commands.insert_resource(MouseInteraction::new(
                    cursor_world_pos,
                    time.elapsed(),
                    candidates,
                ));

                if is_double_click {
                    if let Some((_, entity_selectable)) = below.first() {
                        process_double_click(
                            &mut selection,
                            &selectables,
                            &camera,
                            entity_selectable,
                        )?;
                    }
                } else if let Some(entity) = preferred_target(&below) {
                    selection.add(entity);
                }
            }
            ButtonState::Released => {
                if let Some(existing_mouse_interaction) = &existing_mouse_interaction {
                    commands.insert_resource(LastMouseInteraction::from(
                        existing_mouse_interaction,
                        time.elapsed(),
                    ));
                    if !existing_mouse_interaction.counts_as_drag()
                        && let Some(screen_position) = mouse_cursor.screen_space
                    {
                        selection_menu.open(OpenedSelectionMenu {
                            screen_position,
                            position: mouse_cursor.local_hex_position(),
                            entities: existing_mouse_interaction.below.clone(),
                            // Clicks on those don't get here
                            waypoints: Default::default(),
                        });
                    }
                }

                commands.remove_resource::<MouseInteraction>();
            }
        }
    }

    Ok(())
}

/// Ships come and go, so they are often in front of the station or planet the player wanted to click on.
/// Everything else is selected if it's in front.
fn preferred_target(below: &[(Entity, &SelectableEntity)]) -> Option<Entity> {
    let is_preferred =
        |x: &SelectableEntity| matches!(x, SelectableEntity::Station | SelectableEntity::Celestial);
    let preferred = below.iter().find(|(_, x)| is_preferred(x));
    preferred.or(below.first()).map(|(entity, _)| *entity)
}

fn process_double_click(
    selection: &mut Selection,
    selectables: &Selectables,
    camera: &Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    entity_selectable: &SelectableEntity,
) -> BevyResult {
    let (camera, camera_transform) = camera.deref();
    // The corners of the screen, this way zooming is already accounted for
    let corner_a = camera.ndc_to_world(camera_transform, Vec3::new(-1.0, -1.0, 0.0));
    let corner_b = camera.ndc_to_world(camera_transform, Vec3::new(1.0, 1.0, 0.0));
    let (Some(corner_a), Some(corner_b)) = (corner_a, corner_b) else {
        return Err("Unable to calculate the visible area!".into());
    };

    let left = corner_a.x.min(corner_b.x);
    let right = corner_a.x.max(corner_b.x);
    let bottom = corner_a.y.min(corner_b.y);
    let top = corner_a.y.max(corner_b.y);

    selectables
        .visible()
        .filter(|(_, transform, selectable)| {
            if entity_selectable != *selectable {
                return false;
            }

            geometry::overlap_rectangle_with_circle_axis_aligned(
                left,
                right,
                bottom,
                top,
                transform.translation(),
                selectables.clickable_radius.of(selectable, transform),
            )
        })
        .for_each(|(entity, _, _)| {
            selection.add(entity);
        });

    Ok(())
}

fn is_double_click(
    time: &Res<Time<Real>>,
    last_mouse_interaction: &Option<Res<LastMouseInteraction>>,
) -> bool {
    if let Some(last_mouse_interaction) = &last_mouse_interaction {
        last_mouse_interaction.counts_as_click
            && (time.elapsed() - last_mouse_interaction.click_end).as_millis() < DOUBLE_CLICK_TIME
    } else {
        false
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn update_active_mouse_interaction(
    mut selection: Selection,
    mouse_interaction: Option<ResMut<MouseInteraction>>,
    mouse_cursor: Option<Res<MouseCursor>>,
    unselected_entities: Query<
        (
            Entity,
            &GlobalTransform,
            &SelectableEntity,
            &InheritedVisibility,
        ),
        Without<EntityIsSelected>,
    >,
    selected_entities: Query<(Entity, &GlobalTransform, &SelectableEntity), With<EntityIsSelected>>,
    clickable_radius: ClickableRadius,
    camera: Single<&Projection, With<MainCamera>>,
) {
    let Some(mut mouse_interaction) = mouse_interaction else {
        return;
    };

    let Some(mouse_cursor) = mouse_cursor else {
        return;
    };

    if let Some(world_space) = mouse_cursor.world_space {
        let pixel_size = match *camera {
            Projection::Orthographic(x) => x.scale,
            _ => 1.0,
        };
        mouse_interaction.update(world_space, pixel_size);
    }

    if mouse_interaction.counts_as_drag() {
        let left = mouse_interaction.origin.x.min(mouse_interaction.current.x);
        let right = mouse_interaction.origin.x.max(mouse_interaction.current.x);
        let bottom = mouse_interaction.origin.y.min(mouse_interaction.current.y);
        let top = mouse_interaction.origin.y.max(mouse_interaction.current.y);

        unselected_entities
            .iter()
            .filter(|(_, transform, selectable, visibility)| {
                if visibility != &&InheritedVisibility::VISIBLE {
                    return false;
                }

                geometry::overlap_rectangle_with_circle_axis_aligned(
                    left,
                    right,
                    bottom,
                    top,
                    transform.translation(),
                    clickable_radius.of(selectable, transform),
                )
            })
            .for_each(|(entity, _, _, _)| {
                selection.add(entity);
            });

        selected_entities
            .iter()
            .filter(|(_, transform, selectable)| {
                !geometry::overlap_rectangle_with_circle_axis_aligned(
                    left,
                    right,
                    bottom,
                    top,
                    transform.translation(),
                    clickable_radius.of(selectable, transform),
                )
            })
            .for_each(|(entity, _, _)| {
                selection.remove(entity);
            });
    }
}

#[cfg(test)]
mod test {
    use crate::SelectionMenu;
    use crate::entity_selection::mouse_interaction::LastMouseInteraction;
    use crate::test_helpers::*;
    use bevy::prelude::{Real, Time, Vec2};
    use common::components::SelectableEntity;
    use common::states::MouseCursorOverUiState;
    use rstest::rstest;

    #[rstest]
    #[case::station(SelectableEntity::Station)]
    #[case::planet(SelectableEntity::Celestial)]
    fn a_click_prefers_stations_and_planets(#[case] selectable: SelectableEntity) {
        let mut universe = Universe::new();
        let ship = universe.ships[0];
        let building = find_by_name(&mut universe.app, "Station");
        let world = universe.app.world_mut();
        world.entity_mut(building).insert(selectable);
        universe.show(building, Vec2::ZERO, 5.0);
        universe.show(ship, Vec2::ZERO, 10.0);

        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.click(LEFT);
        let selection = [ship, building].map(|x| universe.is_selected(x));
        assert_eq!([false, true], selection);
    }

    #[test]
    fn a_click_selects_whatever_is_in_front_of_everything_else() {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        let gate = find_by_name(&mut universe.app, "Station");
        let world = universe.app.world_mut();
        world.entity_mut(gate).insert(SelectableEntity::Gate);
        universe.show(gate, Vec2::ZERO, 5.0);
        universe.show(ship, Vec2::new(5.0, 0.0), 10.0);
        universe.show(other_ship, Vec2::new(100.0, 0.0), 10.0);

        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.click(LEFT);
        let selection = [ship, other_ship, gate].map(|x| universe.is_selected(x));
        assert_eq!([true, false, false], selection);

        universe.point_at(LEFT_SECTOR, Vec2::new(-10.0, 0.0));
        universe.click(LEFT);
        let selection = [ship, other_ship, gate].map(|x| universe.is_selected(x));
        assert_eq!([false, false, true], selection);
    }

    /// The first click might have opened the menu, as there's something behind the ship.
    #[test]
    fn a_double_click_selects_everything_of_the_same_kind() {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        let station = find_by_name(&mut universe.app, "Station");
        universe.show(station, Vec2::ZERO, 5.0);
        universe.show(ship, Vec2::ZERO, 10.0);
        // Only what's visible on the screen counts, and that's tiny without a window
        universe.show(other_ship, Vec2::new(5.0, 0.0), 10.0);
        let is_menu_open = |universe: &Universe| {
            let menu = universe.app.world().resource::<SelectionMenu>();
            menu.opened().is_some()
        };

        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.click(LEFT);
        assert!(is_menu_open(&universe));
        // Ticks take too long for a real one
        let click_end = universe.app.world().resource::<Time<Real>>().elapsed();
        universe.app.insert_resource(LastMouseInteraction {
            counts_as_click: true,
            click_end,
        });
        universe.click(LEFT);
        assert!(!is_menu_open(&universe));
        let selection = [ship, other_ship, station].map(|x| universe.is_selected(x));
        assert_eq!([true, true, false], selection);
    }

    #[test]
    fn clicks_on_windows_do_not_change_the_selection() {
        let mut universe = Universe::new();
        let ship = universe.ships[0];
        universe.set_state(MouseCursorOverUiState::OverUI);
        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.click(LEFT);
        assert!(universe.is_selected(ship));
        universe.set_state(MouseCursorOverUiState::NotOverUI);
        universe.click(LEFT);
        assert!(!universe.is_selected(ship));
    }
}
