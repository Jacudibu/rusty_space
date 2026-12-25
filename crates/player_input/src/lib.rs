use bevy::app::{App, Plugin};

mod camera;
mod construction_site_placement;
mod entity_selection;
mod pausing;
mod planned_station;
mod ship_commands;
mod waypoints;

pub use camera::{CameraSettings, MainCamera};
pub use construction_site_placement::{
    ConstructionMode, ConstructionSiteTarget, ConstructionSiteTargetSystems,
};
pub use entity_selection::components::EntityIsSelected;
pub use entity_selection::mouse_cursor::{MouseCursor, MouseSectorPosition};
pub use planned_station::PlannedStation;
pub use waypoints::{WaypointHandle, WaypointHandleSystems, WaypointHandles};

/// Lets the player move the camera, select entities, command ships, place stations and pause the game.
pub struct PlayerInputPlugin;
impl Plugin for PlayerInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            camera::CameraPlugin,
            construction_site_placement::ConstructionSitePlacementPlugin,
            entity_selection::plugin::EntitySelectionPlugin,
            pausing::PausingPlugin,
            ship_commands::ShipCommandsPlugin,
            waypoints::WaypointPlugin,
        ));
    }
}
