use bevy::app::{App, Plugin, Update};
use bevy::input::ButtonInput;
use bevy::platform::collections::HashSet;
use bevy::prelude::{IntoScheduleConfigs, MouseButton, Res, ResMut, Resource, State, SystemSet};
use common::states::MouseCursorOverUiState;

/// Makes sure that nobody reacts to a click that's meant for somebody else.
pub struct CaughtClicksPlugin;
impl Plugin for CaughtClicksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CaughtClicks>();
        app.configure_sets(
            Update,
            (
                ClickSystems::Windows,
                ClickSystems::ContextMenu,
                ClickSystems::BuildingPicker,
                ClickSystems::Waypoints,
                ClickSystems::Map,
            )
                .chain(),
        );
        app.add_systems(
            Update,
            catch_clicks_on_windows.in_set(ClickSystems::Windows),
        );
    }
}

/// Everyone who reacts to mouse clicks during [Update], starting with whatever is in front of everything else.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClickSystems {
    Windows,
    ContextMenu,
    BuildingPicker,
    Waypoints,
    Map,
}

/// Contains all mouse buttons whose last click was already meant for somebody.
/// Check this before you react to a click, and catch it if nobody else should do that anymore.
#[derive(Resource, Default)]
pub struct CaughtClicks(HashSet<MouseButton>);

impl CaughtClicks {
    pub fn catch(&mut self, button: MouseButton) {
        self.0.insert(button);
    }

    /// Whether somebody else has already reacted when the button was pressed. That also counts for its release.
    pub fn contains(&self, button: MouseButton) -> bool {
        self.0.contains(&button)
    }
}

fn catch_clicks_on_windows(
    buttons: Res<ButtonInput<MouseButton>>,
    mouse_cursor_over_ui: Res<State<MouseCursorOverUiState>>,
    mut caught_clicks: ResMut<CaughtClicks>,
) {
    for button in buttons.get_just_pressed() {
        match mouse_cursor_over_ui.get() {
            MouseCursorOverUiState::OverUI => caught_clicks.catch(*button),
            // This is a new click, so it's up for grabs
            MouseCursorOverUiState::NotOverUI => {
                caught_clicks.0.remove(button);
            }
        }
    }
}
