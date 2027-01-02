use bevy::app::{App, Plugin};
use bevy::prelude::{IntoScheduleConfigs, OnExit, ResMut, in_state};
use bevy_egui::EguiPrimaryContextPass;
use common::states::ApplicationState;
pub use upgrade_window::UpgradeWindow;

mod assigned_ships;
mod building_picker;
mod colony;
mod counts;
pub mod details;
pub mod entity_list;
mod evil_gate;
pub mod gate;
mod generator;
mod generator_upgrades;
mod goods;
mod our_buildings;
pub mod role;
mod sections;
mod selection_menu;
mod shipyard;
mod station;
mod supply_box;
mod tasks;
mod upgrade_window;
pub mod widgets;
mod workforce;

/// Displays everything that's currently selected.
pub struct SelectionPlugin;
impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpgradeWindow>();
        app.add_systems(
            OnExit(ApplicationState::InGame),
            |mut window: ResMut<UpgradeWindow>| *window = UpgradeWindow::default(),
        );
        app.add_systems(
            EguiPrimaryContextPass,
            (
                counts::draw_selection_counts,
                details::draw_selection_details,
                upgrade_window::draw_upgrade_window,
                building_picker::draw_building_picker,
                selection_menu::draw_selection_menu,
            )
                .chain()
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}
