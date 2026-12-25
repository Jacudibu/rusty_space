pub mod plugin;

use bevy::math::{Dir2, Rot2, Vec2};
use bevy::prelude::{Component, FloatExt};

/// Describes the 2D position of an object within the simulation.
/// (bevy's default [Transform](bevy::prelude::Transform) is only used for rendering in this project.)
#[derive(Component)]
pub struct SimulationTransform {
    pub translation: Vec2,
    pub rotation: Rot2,
    last_translation: Vec2,
    last_rotation: Rot2,
}

/// Scale isn't really used within our Simulation and only serves as visual eye candy.
/// Thus, it's handled separately, allowing us to parallelize systems which require both
/// `all_transforms: Query<&SimulationTransform>`
/// and
/// `entities: Query<(Entity, &mut SimulationScale, [...])`.
#[derive(Component)]
pub struct SimulationScale {
    pub scale: f32,
    last_scale: f32,
}

impl Default for SimulationScale {
    fn default() -> Self {
        Self {
            scale: 1.0,
            last_scale: 1.0,
        }
    }
}

impl From<f32> for SimulationScale {
    fn from(value: f32) -> Self {
        Self {
            scale: value,
            last_scale: value,
        }
    }
}

impl SimulationTransform {
    pub fn from_translation(translation: Vec2) -> Self {
        Self {
            translation,
            rotation: Rot2::IDENTITY,
            last_translation: translation,
            last_rotation: Rot2::IDENTITY,
        }
    }

    pub fn new(translation: Vec2, rotation: Rot2) -> Self {
        Self {
            translation,
            rotation,
            last_translation: translation,
            last_rotation: rotation,
        }
    }

    #[inline]
    pub fn copy_old_values(&mut self) {
        self.last_translation = self.translation;
        self.last_rotation = self.rotation;
    }

    /// Rotate this transform counterclockwise by the given value in radians.
    #[inline]
    pub fn rotate(&mut self, radians: f32) {
        self.rotation *= Rot2::radians(radians);
    }

    /// Returns the current forward direction, depending on the current rotation.
    #[inline]
    #[must_use]
    pub fn forward(&self) -> Dir2 {
        self.rotation * Dir2::Y
    }

    /// Returns the position and rotation in between the last two ticks.
    /// 0.0 is where this was before the last tick, 1.0 is where it is right now.
    #[inline]
    #[must_use]
    pub fn interpolate(&self, overstep_fraction: f32) -> (Vec2, Rot2) {
        (
            self.last_translation
                .lerp(self.translation, overstep_fraction),
            self.last_rotation.nlerp(self.rotation, overstep_fraction),
        )
    }
}

impl SimulationScale {
    /// Returns the scale in between the last two ticks, see [SimulationTransform::interpolate].
    #[inline]
    #[must_use]
    pub fn interpolate(&self, overstep_fraction: f32) -> f32 {
        self.last_scale.lerp(self.scale, overstep_fraction)
    }

    #[inline]
    pub fn copy_old_values(&mut self) {
        self.last_scale = self.scale;
    }
}
