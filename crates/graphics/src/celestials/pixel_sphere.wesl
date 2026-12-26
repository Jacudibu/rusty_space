// Everything that planets and stars have in common: both of them are spheres that spin around their axis, and turned into
// pixel art. Distances are measured in radii. The center is at the origin, and the viewer looks at it along -z.

import bevy_sprite_render::mesh2d::view_bindings::globals;

const TAU: f32 = 6.2831853;

/// How far the poles lean towards the viewer. We'd only see rings from the side without this.
const LEAN: f32 = 0.35;

// ---------------------------------------------------------------------------------------------------------------------
// Pixel art

struct Pixel {
    /// The center of this pixel
    position: vec2<f32>,
    size: f32,
    /// Either -0.5 or 0.5. A checkerboard hides the borders between colors.
    dither: f32,
}

/// Takes the position on the mesh. The other two are the distance from its center to the edges, and how large the pixels are.
fn find_pixel(mesh_uv: vec2<f32>, extent: f32, pixel_size: f32) -> Pixel {
    let uv = (mesh_uv * 2.0 - 1.0) * vec2(extent, -extent);

    // Our pixels are never smaller than those of the screen, everything would flicker otherwise.
    let zoom_level = max(0.0, ceil(log2(fwidth(uv.x) / pixel_size) - 0.25));
    let size = pixel_size * exp2(zoom_level);
    let pixel = floor(uv / size);

    // The checkerboard is only noise if the pixels are too small to see it.
    let is_odd = ((i32(pixel.x) + i32(pixel.y)) & 1) == 1;
    let dither = select(select(-0.5, 0.5, is_odd), 0.0, zoom_level > 0.0);
    return Pixel((pixel + 0.5) * size, size, dither);
}

/// The point on the surface that's visible at this position. It also is the direction in which the surface is facing.
fn find_normal(position: vec2<f32>) -> vec3<f32> {
    return vec3(position, sqrt(max(0.0, 1.0 - dot(position, position))));
}

// ---------------------------------------------------------------------------------------------------------------------
// Orientation

/// From the space of the viewer into one without any tilt, where the axis is y.
fn to_axis(direction: vec3<f32>, tilt: f32) -> vec3<f32> {
    let tilt_sin = sin(tilt);
    let tilt_cos = cos(tilt);
    let upright = vec3(
        direction.x * tilt_cos - direction.y * tilt_sin,
        direction.x * tilt_sin + direction.y * tilt_cos,
        direction.z,
    );
    let lean_sin = sin(LEAN);
    let lean_cos = cos(LEAN);
    return vec3(
        upright.x,
        upright.y * lean_cos + upright.z * lean_sin,
        upright.z * lean_cos - upright.y * lean_sin,
    );
}

/// The direction of the axis from the perspective of the viewer.
fn find_axis(tilt: f32) -> vec3<f32> {
    return vec3(sin(tilt) * cos(LEAN), cos(tilt) * cos(LEAN), sin(LEAN));
}

/// How far something has turned by now.
/// The time starts again after an hour. Nobody notices that, as long as there's a whole number of turns until then.
fn find_angle(turns_per_hour: f32) -> f32 {
    return TAU * fract(turns_per_hour * globals.time / 3600.0);
}

fn spin(direction: vec3<f32>, turns_per_hour: f32) -> vec3<f32> {
    let angle = -find_angle(turns_per_hour);
    let s = sin(angle);
    let c = cos(angle);
    return vec3(direction.x * c + direction.z * s, direction.y, direction.z * c - direction.x * s);
}

// ---------------------------------------------------------------------------------------------------------------------
// Noise

/// Three random numbers from 0 to 1. Integers lead to the same result on every graphics card, unlike the common `fract(sin(x))`.
/// This is pcg3d from "Hash Functions for GPU Rendering", https://jcgt.org/published/0009/03/02/
fn random(cell: vec3<i32>) -> vec3<f32> {
    var v = bitcast<vec3<u32>>(cell) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3(8u)) / 16777216.0;
}

fn noise(position: vec3<f32>) -> f32 {
    let cell = vec3<i32>(floor(position));
    let f = fract(position);
    let t = f * f * (3.0 - 2.0 * f);
    let x00 = mix(random(cell).x, random(cell + vec3(1, 0, 0)).x, t.x);
    let x10 = mix(random(cell + vec3(0, 1, 0)).x, random(cell + vec3(1, 1, 0)).x, t.x);
    let x01 = mix(random(cell + vec3(0, 0, 1)).x, random(cell + vec3(1, 0, 1)).x, t.x);
    let x11 = mix(random(cell + vec3(0, 1, 1)).x, random(cell + vec3(1, 1, 1)).x, t.x);
    return mix(mix(x00, x10, t.y), mix(x01, x11, t.y), t.z);
}

/// Several layers of noise, each of them with more details than the one before. Usually somewhere around 0.5.
fn layered_noise(position: vec3<f32>, layers: i32) -> f32 {
    var result = 0.0;
    var total = 0.0;
    var strength = 1.0;
    var p = position;
    for (var i = 0; i < layers; i++) {
        result += noise(p) * strength;
        total += strength;
        strength *= 0.5;
        // The offset hides that all layers are using the same grid
        p = p * 2.0 + 17.3;
    }
    return result / total;
}
