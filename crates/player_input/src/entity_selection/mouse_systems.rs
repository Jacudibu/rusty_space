use crate::camera::MainCamera;
use crate::caught_clicks::CaughtClicks;
use crate::entity_selection::DOUBLE_CLICK_TIME;
use crate::entity_selection::components::EntityIsSelected;
use crate::entity_selection::mouse_cursor::MouseCursor;
use crate::entity_selection::mouse_interaction::{LastMouseInteraction, MouseInteraction};
use crate::entity_selection::selectables::Selectables;
use bevy::input::ButtonState;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::{
    Camera, Commands, Entity, GlobalTransform, InheritedVisibility, MessageReader, MouseButton,
    Query, Real, Res, ResMut, Single, Time, Vec3, With, Without,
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
    selected_entities: Query<Entity, With<EntityIsSelected>>,
    caught_clicks: Res<CaughtClicks>,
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

                commands.insert_resource(MouseInteraction::new(cursor_world_pos, time.elapsed()));

                for entity in selected_entities.iter() {
                    deselect_entity(&mut commands, entity);
                }

                if let Some((entity, entity_selectable)) =
                    selectables.below(cursor_world_pos).first().copied()
                {
                    if is_double_click(&time, &last_mouse_interaction) {
                        process_double_click(
                            &mut commands,
                            &selectables,
                            &camera,
                            entity_selectable,
                        )?;
                    } else {
                        select_entity(&mut commands, entity);
                    }
                }
            }
            ButtonState::Released => {
                if let Some(existing_mouse_interaction) = &existing_mouse_interaction {
                    commands.insert_resource(LastMouseInteraction::from(
                        existing_mouse_interaction,
                        time.elapsed(),
                    ))
                }

                commands.remove_resource::<MouseInteraction>();
            }
        }
    }

    Ok(())
}

fn process_double_click(
    commands: &mut Commands,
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
                selectable.radius(),
            )
        })
        .for_each(|(entity, _, _)| {
            select_entity(commands, entity);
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
    mut commands: Commands,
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
) {
    let Some(mut mouse_interaction) = mouse_interaction else {
        return;
    };

    let Some(mouse_cursor) = mouse_cursor else {
        return;
    };

    if let Some(world_space) = mouse_cursor.world_space {
        mouse_interaction.update(world_space);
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
                    selectable.radius(),
                )
            })
            .for_each(|(entity, _, _, _)| {
                select_entity(&mut commands, entity);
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
                    selectable.radius(),
                )
            })
            .for_each(|(entity, _, _)| {
                deselect_entity(&mut commands, entity);
            });
    }
}

fn select_entity(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).insert(EntityIsSelected {});
}

fn deselect_entity(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).remove::<EntityIsSelected>();
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::Vec2;
    use common::states::MouseCursorOverUiState;

    #[test]
    fn a_click_selects_whatever_is_in_front() {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        let station = find_by_name(&mut universe.app, "Station");
        universe.show(station, Vec2::ZERO, 5.0);
        universe.show(ship, Vec2::new(5.0, 0.0), 10.0);
        universe.show(other_ship, Vec2::new(100.0, 0.0), 10.0);

        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.click(LEFT);
        let selection = [ship, other_ship, station].map(|x| universe.is_selected(x));
        assert_eq!([true, false, false], selection);

        universe.point_at(LEFT_SECTOR, Vec2::new(-10.0, 0.0));
        universe.click(LEFT);
        let selection = [ship, other_ship, station].map(|x| universe.is_selected(x));
        assert_eq!([false, false, true], selection);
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
