//! All windows and panels of the game.

mod gui;
mod loading_window;
mod save_menu;
mod station_planner;

pub use save_menu::QuicksavePath;

use bevy::app::{App, Plugin};
use bevy_egui::EguiPlugin;

/// Displays what's going on in the universe, and lets the player change it.
pub struct GuiPlugin;
impl Plugin for GuiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EguiPlugin::default(),
            gui::GUIPlugin,
            loading_window::LoadingWindowPlugin,
            save_menu::SaveMenuPlugin,
            station_planner::StationPlannerPlugin,
        ));
    }
}
