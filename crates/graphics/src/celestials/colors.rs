use bevy::color::{Alpha, Color, ColorToComponents, Hue, LinearRgba, Srgba};
use bevy::math::Vec4;
use rand::{Rng, RngExt};

/// Hexadecimal sRGB colors, just like in any graphics program.
pub type Palette = [u32; 5];

/// Shifts all colors of a palette in the same direction. The limit is in degrees.
pub fn with_random_hue(palette: &Palette, limit: f32, rng: &mut impl Rng) -> [Vec4; 5] {
    let hue = rng.random_range(-limit..limit);
    palette.map(|x| LinearRgba::from(Color::from(srgb(x)).rotate_hue(hue)).to_vec4())
}

pub fn opaque(hex: u32) -> Vec4 {
    transparent(hex, 1.0)
}

pub fn transparent(hex: u32, alpha: f32) -> Vec4 {
    LinearRgba::from(srgb(hex)).with_alpha(alpha).to_vec4()
}

pub fn srgb(hex: u32) -> Srgba {
    let [_, red, green, blue] = hex.to_be_bytes();
    Srgba::rgb_u8(red, green, blue)
}
