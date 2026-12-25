use bevy::prelude::Component;

/// Scale isn't really used within our simulation and only serves as visual eye candy.
/// It's still a part of it, as nobody else knows how far a ship is done with docking or how much is left of an asteroid.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct SimulationScale {
    pub scale: f32,
}

impl Default for SimulationScale {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

impl From<f32> for SimulationScale {
    fn from(scale: f32) -> Self {
        Self { scale }
    }
}
