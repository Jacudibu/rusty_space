use bevy::prelude::{
    App, Camera2d, Commands, DespawnOnExit, IntoScheduleConfigs, Name, OnEnter, Plugin, Update,
    in_state,
};

mod camera_settings;
mod focus;
mod main_camera;
mod overview;
mod overview_toggle;
mod panning;
mod zooming;

pub use camera_settings::CameraSettings;

use common::states::{ApplicationState, MouseCursorOverUiState};
pub use main_camera::MainCamera;
pub use overview::MapOverview;
pub use panning::PANNING_KEYS;

/// Inserts the main camera and offers ways to control it.
/// May be configured by editing [CameraSettings].
pub struct CameraPlugin;
impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraSettings>();
        app.init_resource::<MapOverview>();
        app.add_systems(OnEnter(ApplicationState::InGame), spawn_camera);
        app.add_systems(
            Update,
            (
                panning::pan_camera,
                focus::move_camera_to_selection,
                overview_toggle::toggle_overview,
                panning::animate_smooth_camera_panning
                    .after(panning::pan_camera)
                    .after(overview_toggle::toggle_overview)
                    .after(focus::move_camera_to_selection),
                zooming::zoom_camera_with_buttons,
                zooming::zoom_camera_with_scroll_wheel
                    .run_if(in_state(MouseCursorOverUiState::NotOverUI)),
                zooming::animate_smooth_camera_zoom
                    .after(zooming::zoom_camera_with_scroll_wheel)
                    .after(zooming::zoom_camera_with_buttons)
                    .after(overview_toggle::toggle_overview),
                overview::update_overview.after(zooming::animate_smooth_camera_zoom),
            )
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Name::new("Main Camera"),
        Camera2d,
        MainCamera,
        DespawnOnExit(ApplicationState::InGame),
    ));
}
