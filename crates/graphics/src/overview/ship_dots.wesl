// Draws all ships as dots. The mesh only consists of squares without a position, all of that is part of a buffer.

import bevy_sprite_render::mesh2d::view_bindings::view;

// This has to look the same as `Dot` in ship_dots.rs.
struct Dot {
    before: vec2<f32>,
    after: vec2<f32>,
    /// Red, green, blue and alpha, the way they'd be written in CSS.
    color: u32,
    /// In pixels.
    diameter: f32,
}

// This has to look the same as `DotUniform` in ship_dots.rs, which explains what all of these are good for.
struct DotSettings {
    progress: f32,
    pixel_size: f32,
    alpha: f32,
    z: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> settings: DotSettings;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> dots: array<Dot>;

struct DotVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    /// From -1.0 to 1.0, the edge of the circle is one away from the center.
    @location(1) corner: vec2<f32>,
    @location(2) diameter: f32,
}

@vertex
fn vertex(@location(0) corner_and_index: vec3<f32>) -> DotVertex {
    let dot = dots[u32(corner_and_index.z)];
    let corner = corner_and_index.xy;
    let center = mix(dot.before, dot.after, settings.progress);
    let position = center + corner * 0.5 * dot.diameter * settings.pixel_size;
    let color = unpack4x8unorm(dot.color);

    var out: DotVertex;
    out.position = view.clip_from_world * vec4(position, settings.z, 1.0);
    out.color = vec4(to_linear(color.rgb), color.a * settings.alpha);
    out.corner = corner;
    out.diameter = dot.diameter;
    return out;
}

@fragment
fn fragment(in: DotVertex) -> @location(0) vec4<f32> {
    // Smooth edges that are about as wide as a pixel
    let distance_to_edge = (1.0 - length(in.corner)) * 0.5 * in.diameter;
    let coverage = clamp(distance_to_edge + 0.5, 0.0, 1.0);
    return vec4(in.color.rgb, in.color.a * coverage);
}

fn to_linear(color: vec3<f32>) -> vec3<f32> {
    return select(pow((color + 0.055) / 1.055, vec3(2.4)), color / 12.92, color <= vec3(0.04045));
}
