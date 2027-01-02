use bevy::app::{App, Plugin, PreUpdate};
use bevy::input::InputSystems;
use bevy::prelude::{
    AppExtStates, ButtonInput, IntoScheduleConfigs, KeyCode, NextState, Query, Res, ResMut,
    in_state,
};
use bevy_egui::input::{EguiWantsInput, egui_wants_any_keyboard_input};
use bevy_egui::{EguiContexts, EguiInput, EguiPreUpdateSet, egui};
use common::constants::BevyResult;
use common::states::{ApplicationState, MouseCursorOverUiState};

/// Makes sure that whatever the player does within the UI doesn't affect the map behind it.
pub struct InputPlugin;
impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<MouseCursorOverUiState>().add_systems(
            PreUpdate,
            (
                detect_mouse_cursor_over_ui,
                ignore_shortcuts_while_typing
                    .after(InputSystems)
                    .run_if(egui_wants_any_keyboard_input),
                keep_tab_for_the_map
                    .after(EguiPreUpdateSet::ProcessInput)
                    .before(EguiPreUpdateSet::BeginPass)
                    .run_if(in_state(ApplicationState::InGame)),
            ),
        );
    }
}

/// Text fields shouldn't trigger any shortcuts. Egui has its own input handling, so it isn't affected by this.
fn ignore_shortcuts_while_typing(mut keys: ResMut<ButtonInput<KeyCode>>) {
    keys.reset_all();
}

/// Egui would use it to select the first button, and that one would catch all other shortcuts from then on.
/// It still leads to the next text field while the player is typing.
fn keep_tab_for_the_map(wants_input: Res<EguiWantsInput>, mut inputs: Query<&mut EguiInput>) {
    if wants_input.wants_keyboard_input() {
        return;
    }
    for mut input in &mut inputs {
        input.events.retain(|x| {
            !matches!(
                x,
                egui::Event::Key {
                    key: egui::Key::Tab,
                    ..
                }
            )
        });
    }
}

fn detect_mouse_cursor_over_ui(
    mut egui: EguiContexts,
    mut next_state: ResMut<NextState<MouseCursorOverUiState>>,
) -> BevyResult {
    next_state.set_if_different(if egui.ctx_mut()?.is_pointer_over_egui() {
        MouseCursorOverUiState::OverUI
    } else {
        MouseCursorOverUiState::NotOverUI
    });

    Ok(())
}
