// Draws planets as pixel art: a sphere that spins around its axis, and is lit by the star of its sector.
//
// Inspired by PixelPlanets by Deep-Fold (https://github.com/Deep-Fold/PixelPlanets, MIT license), which flattens
// two-dimensional noise onto a circle. This one uses three-dimensional noise on an actual sphere, so there are no seams,
// and everything on the surface (light, shadows, rings) can be calculated in the same space.
//
// Distances are measured in planet radii. The planet itself is at the origin, and the viewer looks at it along -z.

import bevy_sprite_render::mesh2d::{
    functions::get_world_from_local,
    vertex_output::VertexOutput,
    view_bindings::globals,
};

// This has to look the same as `PlanetUniform` in material.rs, which explains what all of these are good for.
struct Planet {
    surface: array<vec4<f32>, 5>,
    detail: vec4<f32>,
    clouds: vec4<f32>,
    atmosphere: vec4<f32>,
    ring: vec4<f32>,
    noise_offset: vec3<f32>,
    is_gas_giant: u32,
    star_position: vec2<f32>,
    has_star: u32,
    extent: f32,
    tilt: f32,
    turns_per_hour: f32,
    sea_level: f32,
    has_lava: u32,
    ice_latitude: f32,
    cloud_cover: f32,
    craters: f32,
    bands: f32,
    turbulence: f32,
    ring_inner: f32,
    ring_outer: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> planet: Planet;

const TAU: f32 = 6.2831853;

/// How large the pixels of our pixel art are.
const PIXEL_SIZE: f32 = 1.0 / 32.0;

/// How far the poles lean towards the viewer. We'd only see rings from the side without this.
const LEAN: f32 = 0.35;

/// How high the star is above the map. If it was at the same height as the planets, only half of them would ever be lit.
const STAR_ELEVATION: f32 = 0.45;

/// What's left of a color for each of the light levels, from the brightest to the darkest one. Shadows are a bit blue.
const LIGHT_LEVELS = array<vec3<f32>, 4>(
    vec3(1.0, 1.0, 1.0),
    vec3(0.50, 0.51, 0.60),
    vec3(0.15, 0.15, 0.26),
    vec3(0.028, 0.030, 0.062),
);

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = (in.uv * 2.0 - 1.0) * vec2(planet.extent, -planet.extent);

    // Pixels of the planet are never smaller than those of the screen, everything would flicker otherwise.
    let zoom_level = max(0.0, ceil(log2(fwidth(uv.x) / PIXEL_SIZE) - 0.25));
    let pixel_size = PIXEL_SIZE * exp2(zoom_level);
    let pixel = floor(uv / pixel_size);
    let position = (pixel + 0.5) * pixel_size;

    // A checkerboard hides the borders between colors, but it's only noise if the pixels are too small to see it.
    let is_odd = ((i32(pixel.x) + i32(pixel.y)) & 1) == 1;
    let dither = select(select(-0.5, 0.5, is_odd), 0.0, zoom_level > 0.0);

    let light = direction_to_star(get_world_from_local(in.instance_index)[3].xy);

    let ring = draw_ring(position, light, dither);
    let distance_to_center = length(position);
    if distance_to_center >= 1.0 {
        let atmosphere = draw_atmosphere(position, distance_to_center, pixel_size, light);
        return select(atmosphere, ring.color, ring.is_visible);
    }

    let normal = vec3(position, sqrt(1.0 - distance_to_center * distance_to_center));
    if ring.is_visible && ring.height > normal.z {
        return ring.color;
    }
    return vec4(draw_planet(normal, light, dither), 1.0);
}

fn direction_to_star(center: vec2<f32>) -> vec3<f32> {
    let offset = planet.star_position - center;
    let distance = length(offset);
    if planet.has_star == 0u || distance < 1.0 {
        return vec3(0.0, 0.0, 1.0);
    }
    return normalize(vec3(offset / distance, STAR_ELEVATION));
}

// ---------------------------------------------------------------------------------------------------------------------
// Light

/// Turns the amount of light into one of the LIGHT_LEVELS. They alternate at the borders in between.
fn light_level(brightness: f32, dither: f32) -> i32 {
    let value = brightness + dither * 0.09;
    // Planets without a star are only lit by all the other ones, which are far away.
    let brightest_level = select(1, 0, planet.has_star == 1u);
    return brightest_level + i32(value < 0.44) + i32(value < 0.14) + i32(value < -0.12);
}

fn shade(color: vec3<f32>, level: i32) -> vec3<f32> {
    return color * LIGHT_LEVELS[clamp(level, 0, 3)];
}

// ---------------------------------------------------------------------------------------------------------------------
// Orientation

/// From the space of the viewer into one where the planet doesn't have a tilt, and its axis is y.
fn to_axis(direction: vec3<f32>) -> vec3<f32> {
    let tilt_sin = sin(planet.tilt);
    let tilt_cos = cos(planet.tilt);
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
fn planet_axis() -> vec3<f32> {
    return vec3(sin(planet.tilt) * cos(LEAN), cos(planet.tilt) * cos(LEAN), sin(LEAN));
}

/// The time starts again after an hour. Nobody notices that, as long as there's a whole number of turns until then.
fn spin(direction: vec3<f32>, turns_per_hour: f32) -> vec3<f32> {
    let angle = -TAU * fract(turns_per_hour * globals.time / 3600.0);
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
    var p = position + planet.noise_offset;
    for (var i = 0; i < layers; i++) {
        result += noise(p) * strength;
        total += strength;
        strength *= 0.5;
        // The offset hides that all layers are using the same grid
        p = p * 2.0 + 17.3;
    }
    return result / total;
}

// ---------------------------------------------------------------------------------------------------------------------
// The planet itself

fn draw_planet(normal: vec3<f32>, light: vec3<f32>, dither: f32) -> vec3<f32> {
    let surface = to_axis(normal);
    let light_on_surface = to_axis(light);
    let brightness = dot(normal, light);

    var color: vec3<f32>;
    if planet.is_gas_giant == 1u {
        let level = light_level(brightness, dither) + ring_shadow(normal, light);
        color = shade(gas_color(surface, dither), level);
    } else {
        color = draw_solid_planet(surface, light_on_surface, brightness, dither);
    }

    // The atmosphere is thicker where we look at it from the side
    let haze = planet.atmosphere.a * smoothstep(0.75, 1.0, 1.0 - normal.z) * smoothstep(-0.1, 0.6, brightness);
    return mix(color, planet.atmosphere.rgb, floor(haze * 4.0 + dither * 0.5 + 0.5) / 4.0);
}

fn draw_atmosphere(position: vec2<f32>, distance_to_center: f32, pixel_size: f32, light: vec3<f32>) -> vec4<f32> {
    let brightness = dot(vec3(position / distance_to_center, 0.0), light);
    let is_visible = distance_to_center < 1.0 + pixel_size && brightness > 0.1;
    return vec4(planet.atmosphere.rgb, planet.atmosphere.a * 0.6 * f32(is_visible));
}

fn height(position: vec3<f32>) -> f32 {
    let value = layered_noise(position * 2.1, 5);
    // Lava fills cracks instead of oceans. Everything that's close to 0.5 looks like a network of thin lines.
    return select(value, abs(value - 0.5) * 4.0, planet.has_lava == 1u);
}

fn draw_solid_planet(surface: vec3<f32>, light: vec3<f32>, brightness: f32, dither: f32) -> vec3<f32> {
    let position = spin(surface, planet.turns_per_hour);
    let light_direction = spin(light, planet.turns_per_hour);
    // Along the ground, towards the light
    let towards_light = light_direction - position * dot(position, light_direction);

    let ground = height(position);
    let is_liquid = ground < planet.sea_level;
    var level = light_level(brightness, dither);
    var color: vec3<f32>;

    let ice = abs(position.y) + (ground - 0.5) * 0.9;
    if ice > planet.ice_latitude {
        color = planet.detail.rgb;
        level += i32(ice < planet.ice_latitude + 0.06);
    } else if is_liquid {
        let depth = select(0.87, 0.5, planet.has_lava == 1u);
        let is_deep = ground + dither * 0.01 < planet.sea_level * depth;
        color = select(planet.surface[1], planet.surface[0], is_deep).rgb;
        // Lava is its own source of light
        level = select(level, 0, planet.has_lava == 1u);
    } else {
        let above_sea = (ground - planet.sea_level) / (1.0 - planet.sea_level) + dither * 0.02;
        color = planet.surface[2 + i32(above_sea > 0.12) + i32(above_sea > 0.3)].rgb;
        // Slopes that face away from the light are darker
        level += i32(height(position + towards_light * 0.07) > ground + 0.035);
    }

    if planet.craters > 0.0 {
        level += crater_shadow(position * 2.3, towards_light, planet.craters);
        level += crater_shadow(position * 5.1, towards_light, planet.craters);
    }

    if planet.cloud_cover > 0.0 {
        let cloud_position = spin(surface, planet.turns_per_hour + 6.0);
        let cloud_light = spin(light, planet.turns_per_hour + 6.0);
        let density = cloud_density(cloud_position);
        let density_towards_light = cloud_density(cloud_position + cloud_light * 0.09);
        if density > 1.0 - planet.cloud_cover {
            let is_in_shadow = density_towards_light > density + 0.12;
            return shade(planet.clouds.rgb, light_level(brightness + 0.1, dither) + i32(is_in_shadow));
        }
        // Clouds are above the ground, so their shadows are a bit further away from the light
        level += i32(density_towards_light > 1.0 - planet.cloud_cover);
    }

    return shade(color, level);
}

/// Stretched along the equator, because that's the direction in which the wind blows.
fn cloud_density(position: vec3<f32>) -> f32 {
    let stretched = position * vec3(1.6, 3.6, 1.6) + 31.7;
    let swirl = noise(stretched * 1.3 + planet.noise_offset);
    return smoothstep(0.25, 0.75, layered_noise(stretched + swirl * 0.9, 4));
}

/// Every cell of the grid might contain a crater. One side of it is in the shadow, the other one catches more light.
fn crater_shadow(position: vec3<f32>, towards_light: vec3<f32>, amount: f32) -> i32 {
    let cell = vec3<i32>(floor(position));
    var result = 0;
    for (var i = 0; i < 27; i++) {
        let neighbor = cell + vec3(i % 3, (i / 3) % 3, i / 9) - 1;
        let numbers = random(neighbor + vec3<i32>(planet.noise_offset * 10.0));
        if fract(numbers.x * 7.0 + numbers.y * 5.0) > amount {
            continue;
        }
        let center = vec3<f32>(neighbor) + 0.25 + 0.5 * numbers;
        let radius = 0.18 + 0.26 * numbers.z;
        let offset = position - center;
        let distance = length(offset);
        if distance < radius {
            let slope = dot(offset / radius, towards_light);
            result = max(result, 1 + i32(slope > 0.35));
        } else if distance < radius * 1.25 && dot(offset / distance, towards_light) < -0.3 {
            result = min(result, -1);
        }
    }
    return result;
}

fn gas_color(surface: vec3<f32>, dither: f32) -> vec3<f32> {
    let position = spin(surface, planet.turns_per_hour);
    let swirl = layered_noise(position * vec3(2.2, 7.0, 2.2), 4) - 0.5;
    let latitude = position.y + swirl * planet.turbulence;

    // A single storm, somewhere next to the equator
    let storm = position - normalize(vec3(0.75, -0.38, 0.55));
    let storm_size = length(storm * vec3(1.0, 2.1, 1.0)) + swirl * 0.12;
    if storm_size < 0.27 {
        return select(planet.surface[4], planet.detail, storm_size < 0.21).rgb;
    }

    let band = layered_noise(vec3(0.0, latitude * planet.bands, 0.0), 3);
    let value = smoothstep(0.22, 0.78, band + swirl * 0.35) * 5.0 + dither * 0.35;
    return planet.surface[clamp(i32(floor(value)), 0, 4)].rgb;
}

// ---------------------------------------------------------------------------------------------------------------------
// Rings

struct Ring {
    is_visible: bool,
    /// Anything above the surface of the planet is in front of it.
    height: f32,
    color: vec4<f32>,
}

/// Rings consist of lots of thin ones with gaps in between. Returns their brightness, or nothing if there's a gap.
fn ring_density(distance: f32) -> f32 {
    if distance < planet.ring_inner || distance > planet.ring_outer {
        return 0.0;
    }
    let density = noise(vec3(distance * 13.0, 0.5, 0.5) + planet.noise_offset);
    return select(density, 0.0, density < 0.27);
}

fn draw_ring(position: vec2<f32>, light: vec3<f32>, dither: f32) -> Ring {
    var ring = Ring(false, 0.0, vec4(0.0));
    if planet.ring_outer == 0.0 {
        return ring;
    }

    let axis = planet_axis();
    let height = -dot(position, axis.xy) / axis.z;
    let point = vec3(position, height);
    let density = ring_density(length(point));
    if density == 0.0 {
        return ring;
    }

    let distance_to_light = dot(point, light);
    let is_behind_planet = distance_to_light < 0.0 && length(point - light * distance_to_light) < 1.0;
    let level = i32(density + dither * 0.1 < 0.5) + select(0, 2, is_behind_planet) + i32(planet.has_star == 0u);
    ring.is_visible = true;
    ring.height = height;
    ring.color = vec4(shade(planet.ring.rgb, level), 1.0);
    return ring;
}

/// Whether there's a ring in between the light and the surface.
fn ring_shadow(normal: vec3<f32>, light: vec3<f32>) -> i32 {
    if planet.ring_outer == 0.0 {
        return 0;
    }
    let axis = planet_axis();
    let distance = -dot(normal, axis) / dot(light, axis);
    return i32(distance > 0.0 && ring_density(length(normal + light * distance)) > 0.0);
}
