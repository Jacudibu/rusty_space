use crate::caught_clicks::ClickSystems;
use crate::entity_selection::gizmos::{
    MouseInteractionGizmos, draw_colliders, draw_cursor_circle, draw_mouse_interactions,
};
use crate::entity_selection::mouse_cursor::{MouseCursor, update_mouse_cursor_position};
use crate::entity_selection::mouse_interaction::MouseInteraction;
use crate::entity_selection::mouse_systems::{
    process_mouse_clicks, update_active_mouse_interaction,
};
use crate::entity_selection::selected_fleet::{SelectedFleet, update_selected_fleet};
use bevy::prelude::{
    App, AppGizmoBuilder, Commands, IntoScheduleConfigs, OnExit, Plugin, PreUpdate, Update,
    in_state,
};
use common::states::ApplicationState;

const DRAW_DEBUG_GIZMOS: bool = false;

pub struct EntitySelectionPlugin;
impl Plugin for EntitySelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<MouseInteractionGizmos>()
            .insert_resource(MouseCursor::default())
            .init_resource::<SelectedFleet>()
            .add_systems(OnExit(ApplicationState::InGame), reset_mouse_state)
            .add_systems(
                PreUpdate,
                update_mouse_cursor_position.run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                Update,
                (
                    process_mouse_clicks.in_set(ClickSystems::Map),
                    update_active_mouse_interaction,
                    draw_mouse_interactions,
                    update_selected_fleet.after(ClickSystems::Map),
                )
                    .run_if(in_state(ApplicationState::InGame)),
            );

        if DRAW_DEBUG_GIZMOS {
            app.add_systems(Update, (draw_colliders, draw_cursor_circle));
        }
    }
}

/// The cursor might be pointing at a sector that's about to be despawned, and other universes have other fleets.
fn reset_mouse_state(mut commands: Commands) {
    commands.insert_resource(MouseCursor::default());
    commands.insert_resource(SelectedFleet::default());
    commands.remove_resource::<MouseInteraction>();
}
