use bevy::app::{App, Plugin};
use bevy_egui::EguiPrimaryContextPass;

mod counts;
mod details;
mod generator;
pub mod role;
mod shipyard;
mod station;
mod tasks;

/// Displays everything that's currently selected.
pub struct SelectionPlugin;
impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            (
                counts::draw_selection_counts,
                details::draw_selection_details,
            ),
        );
    }
}
