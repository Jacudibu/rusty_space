use crate::components::Engine;
use bevy::prelude::Component;

/// Fake Physics for ship movement. Has some helper methods to stir the ship depending on its engine.
#[derive(Component, Default)]
pub struct ShipVelocity {
    /// The ships' current forward velocity
    pub forward: f32,

    /// The ships' current angular velocity
    pub angular: f32,

    /// Ships are slower than they could be if they wait for others. Set again in every tick.
    pub speed_limit: Option<f32>,
}

impl ShipVelocity {
    /// Will immediately set forward & angular momentum to 0.
    pub fn halt_all_movement(&mut self) {
        self.forward = 0.0;
        self.angular = 0.0;
    }

    pub fn accelerate(&mut self, engine: &Engine, delta_seconds: f32) {
        let limit = self.speed_limit.unwrap_or(f32::INFINITY);
        let max_speed = engine.max_speed.min(limit);
        self.forward = if self.forward > max_speed {
            (self.forward - engine.deceleration * delta_seconds).max(max_speed)
        } else {
            (self.forward + engine.acceleration * delta_seconds).min(max_speed)
        };
    }

    pub fn decelerate(&mut self, engine: &Engine, delta_seconds: f32) {
        self.forward -= engine.deceleration * delta_seconds;
        if self.forward < 0.0 {
            self.forward = 0.0;
        }
    }

    pub fn turn_right(&mut self, engine: &Engine, delta_seconds: f32) {
        self.angular -= engine.angular_acceleration * delta_seconds;
        if self.angular < -engine.max_angular_speed {
            self.angular = -engine.max_angular_speed;
        }
    }

    pub fn turn_left(&mut self, engine: &Engine, delta_seconds: f32) {
        self.angular += engine.angular_acceleration * delta_seconds;
        if self.angular > engine.max_angular_speed {
            self.angular = engine.max_angular_speed;
        }
    }
}
