use crate::session_data::ship_configs::EngineStats;
use bevy::prelude::Component;

/// A component for all entities which can move through space on their own, holding all relevant values.
#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct Engine {
    pub max_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,

    pub max_angular_speed: f32,
    pub angular_acceleration: f32,
}

/// How much faster this ship is than others with the same engine, in percent. It depends on the
/// [upgrades](game_data::UpgradeEffect::ShipSpeed) of the sector, and is already part of the [Engine].
#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct SpeedBonus(pub u32);

impl Engine {
    /// It takes the same time as before to reach the new speed. Turning doesn't get any faster.
    #[must_use]
    pub fn with_speed_bonus(self, percent: u32) -> Self {
        let factor = (100 + percent) as f32 / 100.0;
        Self {
            max_speed: self.max_speed * factor,
            acceleration: self.acceleration * factor,
            deceleration: self.deceleration * factor,
            ..self
        }
    }
}

impl From<&EngineStats> for Engine {
    fn from(value: &EngineStats) -> Self {
        Self {
            max_speed: value.max_speed,
            acceleration: value.acceleration,
            deceleration: value.deceleration,
            max_angular_speed: value.max_angular_speed,
            angular_acceleration: value.angular_acceleration,
        }
    }
}
