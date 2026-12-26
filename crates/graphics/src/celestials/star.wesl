// Draws stars as pixel art: a sphere of boiling plasma that's surrounded by flames.

import bevy_sprite_render::mesh2d::{
    vertex_output::VertexOutput,
    view_bindings::globals,
};
import super::pixel_sphere::{
    Pixel, find_angle, find_normal, find_pixel, layered_noise, noise, random, spin, to_axis,
};

// This has to look the same as `StarUniform` in materials.rs, which explains what all of these are good for.
struct Star {
    colors: array<vec4<f32>, 5>,
    noise_offset: vec3<f32>,
    extent: f32,
    pixel_size: f32,
    tilt: f32,
    turns_per_hour: f32,
    granules: f32,
    spots: f32,
    flames: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> star: Star;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let pixel = find_pixel(in.uv, star.extent, star.pixel_size);
    let distance_to_center = length(pixel.position);
    if distance_to_center >= 1.0 {
        return draw_flames(pixel, distance_to_center);
    }
    return vec4(draw_surface(find_normal(pixel.position), pixel.dither), 1.0);
}

fn draw_surface(normal: vec3<f32>, dither: f32) -> vec3<f32> {
    let position = spin(to_axis(normal, star.tilt), star.turns_per_hour);

    // Some regions are more active than others. The edges are darker, because we don't see as deep into the star over there.
    let regions = layered_noise(position * 2.2 + star.noise_offset, 3) - 0.5;
    let edge = 1.0 - normal.z;
    // Granules with straight borders look like cobblestone
    let bend = noise(position * star.granules * 1.5 + star.noise_offset) * 0.9;
    let heat = 0.5 + 0.22 * granule(position * star.granules + bend) + 0.9 * regions - 0.22 * edge * edge;
    let color = clamp(i32(floor(heat * 5.0 + dither * 0.5)), 1, 4) - spot(position);
    return star.colors[max(color, 0)].rgb;
}

/// They are darker than everything around them, especially in the middle. Returns by how many colors.
fn spot(position: vec3<f32>) -> i32 {
    // They only appear on both sides of the equator, but never at the poles.
    let latitude = abs(position.y);
    if star.spots == 0.0 || latitude < 0.08 || latitude > 0.65 {
        return 0;
    }
    let depth = layered_noise(position * 4.3 + star.noise_offset + 57.1, 3) - mix(0.78, 0.6, star.spots);
    return 2 * i32(depth > 0.0) + 2 * i32(depth > 0.045);
}

/// Hot plasma rises in the middle of each granule, and sinks down again at the border to the next one.
/// Returns 0.0 at the borders, and up to 1.0 in the middle.
fn granule(position: vec3<f32>) -> f32 {
    let cell = vec3<i32>(floor(position));
    var closest = 9.0;
    var second = 9.0;
    for (var i = 0; i < 27; i++) {
        let neighbor = cell + vec3(i % 3, (i / 3) % 3, i / 9) - 1;
        let numbers = random(neighbor + vec3<i32>(star.noise_offset * 10.0));
        // All of them are moving in circles, that's why it looks like it's boiling.
        let angle = find_angle(floor(180.0 + 240.0 * numbers.z)) + 6.28 * numbers.x;
        let center = vec3<f32>(neighbor) + 0.5 + 0.35 * vec3(cos(angle), sin(angle), numbers.y * 2.0 - 1.0);
        let distance = distance(position, center);
        second = min(second, max(distance, closest));
        closest = min(closest, distance);
    }
    return smoothstep(0.02, 0.3, second - closest);
}

fn draw_flames(pixel: Pixel, distance_to_center: f32) -> vec4<f32> {
    let height = distance_to_center - 1.0;
    let direction = pixel.position / distance_to_center;

    // They flow away from the star. There's a tiny jump once per hour when the time starts again, but they never stand still anyway.
    let flow = vec3(direction * 3.2, height * 2.5 - globals.time * 0.22);
    let heat = layered_noise(flow + star.noise_offset, 3) * 1.5 - 0.2 - height / star.flames + pixel.dither * 0.06;
    if heat > 0.12 {
        return vec4(star.colors[1 + i32(heat > 0.3) + i32(heat > 0.5)].rgb, 1.0);
    }

    let glow = max(0.0, 1.0 - height / (star.extent - 1.0));
    let alpha = floor(glow * glow * 5.0 + pixel.dither * 0.7 + 0.5) / 5.0;
    return vec4(star.colors[1].rgb, alpha * 0.4);
}
