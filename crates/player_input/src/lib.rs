use bevy::app::{App, Plugin};

mod building_picker;
mod camera;
mod caught_clicks;
mod construction_site_placement;
mod context_menu;
mod entity_selection;
mod pausing;
mod selection_menu;
mod task_icons;
#[cfg(test)]
mod test_helpers;
mod waypoints;

pub use building_picker::{AssignableBuildings, BuildingJob, BuildingPicker};
pub use camera::{CameraPlugin, CameraSettings, MainCamera, MapOverview, PANNING_KEYS};
pub use caught_clicks::ClickSystems;
pub use construction_site_placement::{
    ConstructionMode, ConstructionSiteTarget, ConstructionSiteTargetSystems, PlacedStation,
};
pub use context_menu::{ContextMenu, OpenedContextMenu};
pub use entity_selection::components::EntityIsSelected;
pub use entity_selection::mouse_cursor::{MouseCursor, MouseSectorPosition};
pub use entity_selection::selected_fleet::{InSelectedFleet, SelectedFleet};
pub use entity_selection::selected_ships::SelectedShips;
pub use entity_selection::selection::Selection;
pub use selection_menu::{OpenedSelectionMenu, SelectionMenu};
pub use task_icons::ShowTaskIcons;
pub use waypoints::{WaypointHandle, WaypointHandles};

/// Lets the player move the camera, select entities, command ships, place stations and pause the game.
pub struct PlayerInputPlugin;
impl Plugin for PlayerInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            building_picker::BuildingPickerPlugin,
            camera::CameraPlugin,
            caught_clicks::CaughtClicksPlugin,
            construction_site_placement::ConstructionSitePlacementPlugin,
            context_menu::ContextMenuPlugin,
            entity_selection::plugin::EntitySelectionPlugin,
            pausing::PausingPlugin,
            selection_menu::SelectionMenuPlugin,
            task_icons::TaskIconsPlugin,
            waypoints::WaypointPlugin,
        ));
    }
}
