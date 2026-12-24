use bevy::math::{VectorSpace, ops};
use bevy::prelude::{Dir2, Resource, Vec2};

/// Contains 360 precomputed values pointing at the outline of a uniform sphere, allowing us to skip computing these values multiple times per frame.
#[derive(Resource)]
pub struct PrecomputedOrbitDirections {
    directions: [Dir2; 360],
}

impl Default for PrecomputedOrbitDirections {
    fn default() -> Self {
        Self {
            directions: std::array::from_fn(|i| {
                let angle = (i as f32).to_radians();
                Dir2::new_unchecked(Vec2 {
                    x: ops::cos(angle),
                    y: ops::sin(angle),
                })
            }),
        }
    }
}

impl PrecomputedOrbitDirections {
    /// Returns the local position of something with the given distance to the center. The angle is in degrees.
    pub fn local_position(&self, radius: f32, angle: f64) -> Vec2 {
        let index = angle as usize % 360;
        let t = angle.fract() as f32;

        let a = self.directions[index];
        let b = self.directions[(index + 1) % 360];

        Vec2 {
            x: radius * a.x.lerp(b.x, t),
            y: radius * a.y.lerp(b.y, t),
        }
    }
}
