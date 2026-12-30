//! Collection of constants which are used all over the place.
//!
//! Ideally, the values in here should be extracted into a resource at some point to be configurable
//! by the player and mods.

use crate::simulation_time::Milliseconds;
use bevy::prelude::Color;
use game_data::{ItemId, REFINED_METALS_ITEM_ID, WAFER_ITEM_ID};
use std::ops::{Range, RangeInclusive};

/// Wrapper for [bevy::prelude::Result] to avoid confusion with rust's built-in [Result] type.
pub type BevyResult = bevy::prelude::Result;

pub const SECONDS_TO_TRAVEL_THROUGH_GATE: f32 = 2.0;

pub const ASTEROID_ORE_RANGE: Range<u32> = 200..500;
pub const ASTEROID_VELOCITY_RANDOM_RANGE: Range<f32> = 0.8..1.2;
pub const ASTEROID_ROTATION_RANDOM_RANGE: Range<f32> = -0.001..0.001;

pub const TICKS_PER_SECOND: f64 = 10.0;

/// How big should our sectors be? This is the radius of the hexagon's circumcircle (The circle which touches all six corners).
/// Counts for a [normal one](crate::types::sector_size::SectorSize::NORMAL), and so does everything below that's based on it.
pub const SECTOR_SIZE: f32 = 600.0;
/// How much of [SECTOR_SIZE] is actually part of the sector. This is where the borders are drawn and stuff starts despawning.
pub const SECTOR_AREA_PERCENTAGE: f32 = 0.99;
/// The Radius of a sector's incircle (the circle which touches all six edges) with [SECTOR_AREA_PERCENTAGE] taken into account.
pub const SECTOR_INCIRCLE_RADIUS: f32 = SECTOR_SIZE * SECTOR_AREA_PERCENTAGE * 0.8666666;

/// The minimum distance between stations, to the sector edges and between planet orbits.
/// Everything that's already there needs its own [radius](crate::components::SelectableEntity::radius) on top of that.
pub const MINIMUM_DISTANCE_BETWEEN_STATIONS: f32 = 100.0;

pub const ASTEROID_RESPAWN_TIME: Milliseconds = 5000;
/// All asteroids come at least this close to the center of their sector.
/// Needs to be smaller than [SECTOR_INCIRCLE_RADIUS], otherwise their way through the sector might be too short.
pub const ASTEROID_AREA_RADIUS: f32 = SECTOR_SIZE * 0.8;

/// From the innermost to the outermost asteroid of a belt, including the size of the asteroids themselves.
pub const ASTEROID_BELT_WIDTHS: RangeInclusive<f32> = 56.0..=168.0;

/// Basically a multiplier for orbit speeds
pub const GRAVITATIONAL_CONSTANT: f32 = 0.066743;

pub const SIMULTANEOUS_CONSTRUCTION_SITE_INTERACTIONS: u32 = 4;
pub const CONSTRUCTION_SITE_SHIP_CAPACITY: u32 = 20;

/// How long a new colony may go without any deliveries or any construction progress before the planet is free again.
pub const COLONY_FOUNDING_TIMEOUT: Milliseconds = 5 * MILLISECONDS_PER_MINUTE;

/// How fast colonies are able to construct new buildings on their own. That's as much as a single construction tool.
pub const COLONY_BUILD_POWER: u32 = 10;

/// What it takes to get a ship away from a planet.
pub const ENERGY_CELLS_PER_LAUNCH: u32 = 5;
/// Every spaceport keeps enough energy cells for this many launches, nothing else may use them.
pub const LAUNCHES_IN_RESERVE: u32 = 10;

/// How many modules of a single type a station may have. Nobody needs that many, but somebody might ask for billions.
pub const MAX_AMOUNT_OF_A_MODULE: u32 = 1_000;

/// How many ships may dock at a generator at once.
pub const GENERATOR_SHIP_CAPACITY: u32 = 20;
pub const SIMULTANEOUS_GENERATOR_INTERACTIONS: u32 = 4;
/// What it takes to own a sector, even if there's nothing inside.
pub const ENERGY_CELLS_PER_SECTOR_AND_MINUTE: u32 = 10;
/// What every single module inside a sector adds on top of that.
pub const ENERGY_CELLS_PER_MODULE_AND_MINUTE: u32 = 2;
/// How long a generator keeps on running if nobody delivers any more energy cells.
pub const GENERATOR_STORAGE_IN_MINUTES: u32 = 10;
/// How much more an empty generator pays for energy cells, compared to a full one.
pub const EMPTY_GENERATOR_PRICE_FACTOR: u32 = 10;

/// How much of each supply the workers of a single module use up, even if there's nothing to do.
pub const SUPPLIES_PER_MODULE_AND_MINUTE: u32 = 1;
/// Stations order new supplies for their workers until there's enough for this long.
pub const SUPPLY_STORAGE_IN_MINUTES: u32 = 60;
/// How fast the workers of a station get used to having more or less than before, in tenths of a percent.
/// It takes a bit more than 8 minutes until unhappy workers are completely happy.
pub const HAPPINESS_CHANGE_PER_SECOND: u32 = 2;

/// How many ships may dock at a closed gate at once.
pub const CLOSED_GATE_SHIP_CAPACITY: u32 = 20;
pub const SIMULTANEOUS_CLOSED_GATE_INTERACTIONS: u32 = 4;
/// What it takes to open a gate, unless the universe says something else for that one.
pub const GOODS_TO_OPEN_A_GATE: [(ItemId, u32); 2] =
    [(REFINED_METALS_ITEM_ID, 400), (WAFER_ITEM_ID, 50)];

pub const SIMULTANEOUS_PLANET_INTERACTIONS: u32 = 8;
pub const DOCKING_DISTANCE_TO_STATION: f32 = 24.0;
pub const DOCKING_DISTANCE_TO_STATION_SQUARED: f32 =
    DOCKING_DISTANCE_TO_STATION * DOCKING_DISTANCE_TO_STATION;

/// How close ships get to the one they are following.
pub const DISTANCE_TO_FOLLOWED_SHIP: f32 = 32.0;

pub const SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES: u64 = 2;

pub mod colors {
    use bevy::color::{Color, LinearRgba};

    /// The color which should be used for valid preview items.
    pub const VALID_PREVIEW_COLOR: Color = Color::LinearRgba(LinearRgba::new(0.0, 1.0, 0.0, 0.75));
    /// The color which should be used for invalid preview items.
    pub const INVALID_PREVIEW_COLOR: Color =
        Color::LinearRgba(LinearRgba::new(1.0, 0.0, 0.0, 0.75));
    /// The color which should be used for orbit previews
    pub const ORBIT_PREVIEW_COLOR: Color = Color::linear_rgba(0.0, 0.0, 1.0, 0.75);
}

pub const ONE_SECOND_IN_MILLISECONDS: Milliseconds = 1000;
pub const MILLISECONDS_PER_MINUTE: Milliseconds = 60 * ONE_SECOND_IN_MILLISECONDS;

pub const NEUTRAL_COLOR: Color = Color::Srgba(bevy::color::palettes::basic::SILVER);
