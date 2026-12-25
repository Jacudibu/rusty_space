use bevy::app::{App, Plugin};

mod camera;
mod entity_selection;
mod pausing;
mod ship_commands;

pub use camera::{CameraSettings, MainCamera};
pub use entity_selection::components::EntityIsSelected;
pub use entity_selection::mouse_cursor::{MouseCursor, MouseSectorPosition};

/// Lets the player move the camera, select entities, command ships and pause the game.
pub struct PlayerInputPlugin;
impl Plugin for PlayerInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            camera::CameraPlugin,
            entity_selection::plugin::EntitySelectionPlugin,
            pausing::PausingPlugin,
            ship_commands::ShipCommandsPlugin,
        ));
    }
}
