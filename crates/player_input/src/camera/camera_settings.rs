use bevy::prelude::Resource;

/// A resource to store all settings for the camera which might be changed by the user.
#[derive(Resource)]
pub struct CameraSettings {
    pub pan_speed: f32,
    /// Per second, 1.0 makes everything about 2.7 times as large or small.
    pub zoom_speed_keyboard: f32,
    /// Same here, but for every step of the mouse wheel.
    pub zoom_speed_mouse: f32,
}

impl Default for CameraSettings {
    fn default() -> Self {
        CameraSettings {
            pan_speed: 1000.0,
            zoom_speed_keyboard: 2.0,
            zoom_speed_mouse: 0.2,
        }
    }
}
