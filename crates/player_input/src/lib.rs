use bevy::app::{App, Plugin};

mod camera;
mod entity_selection;
mod ship_commands;

pub use camera::{CameraSettings, MainCamera};
pub use entity_selection::components::EntityIsSelected;
pub use entity_selection::mouse_cursor::{MouseCursor, MouseSectorPosition};

/// Lets the player move the camera, select entities and command ships.
pub struct PlayerInputPlugin;
impl Plugin for PlayerInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            camera::CameraPlugin,
            entity_selection::plugin::EntitySelectionPlugin,
            ship_commands::ShipCommandsPlugin,
        ));
    }
}
