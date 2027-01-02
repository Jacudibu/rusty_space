use bevy::app::{App, Plugin};
use bevy::prelude::{IntoScheduleConfigs, in_state};
use bevy_egui::EguiPrimaryContextPass;
use common::states::ApplicationState;

mod building_picker;
mod colony;
mod counts;
pub mod details;
pub mod entity_list;
mod gate;
mod generator;
mod goods;
mod our_buildings;
pub mod role;
mod sections;
mod selection_menu;
mod shipyard;
mod station;
mod supply_box;
mod tasks;
mod widgets;
mod workforce;

/// Displays everything that's currently selected.
pub struct SelectionPlugin;
impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            (
                counts::draw_selection_counts,
                details::draw_selection_details,
                building_picker::draw_building_picker,
                selection_menu::draw_selection_menu,
            )
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}
