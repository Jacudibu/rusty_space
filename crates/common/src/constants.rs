//! Collection of constants which are used all over the place.
//!
//! Ideally, the values in here should be extracted into a resource at some point to be configurable
//! by the player and mods.

use crate::simulation_time::Milliseconds;
use bevy::prelude::Color;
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

/// How long a new colony may go without any construction progress before the planet is free again.
pub const COLONY_FOUNDING_TIMEOUT: Milliseconds = 5 * MILLISECONDS_PER_MINUTE;

/// How fast colonies are able to construct new buildings on their own. That's as much as a single construction tool.
pub const COLONY_BUILD_POWER: u32 = 10;

/// How many modules of a single type a station may have. Nobody needs that many, but somebody might ask for billions.
pub const MAX_AMOUNT_OF_A_MODULE: u32 = 1_000;

/// What it takes to own a sector, even if there's nothing inside.
pub const ENERGY_CELLS_PER_SECTOR_AND_MINUTE: u32 = 10;
/// What every single module inside a sector adds on top of that.
pub const ENERGY_CELLS_PER_MODULE_AND_MINUTE: u32 = 2;
/// Turrets don't need a lot, so that many defense modules only count as a single one.
pub const DEFENSE_MODULES_PER_NORMAL_MODULE: u32 = 5;
/// How long a generator keeps on running if nobody delivers any more energy cells.
pub const GENERATOR_STORAGE_IN_MINUTES: u32 = 10;
/// How many upgrades fit into a single generator.
pub const MAX_GENERATOR_UPGRADES: u32 = 3;

/// How much of each supply the workers of a single module use up, even if there's nothing to do.
pub const SUPPLIES_PER_MODULE_AND_MINUTE: u32 = 1;
/// Stations order new supplies for their workers until there's enough for this long.
pub const SUPPLY_STORAGE_IN_MINUTES: u32 = 60;
/// How fast the workers of a station get used to having more or less than before, in tenths of a percent.
/// It takes a bit more than 8 minutes until unhappy workers are completely happy.
pub const HAPPINESS_CHANGE_PER_SECOND: u32 = 2;

pub const SIMULTANEOUS_PLANET_INTERACTIONS: u32 = 8;
pub const DOCKING_DISTANCE_TO_STATION: f32 = 24.0;
pub const DOCKING_DISTANCE_TO_STATION_SQUARED: f32 =
    DOCKING_DISTANCE_TO_STATION * DOCKING_DISTANCE_TO_STATION;

/// How close ships get to the one they are following.
pub const DISTANCE_TO_FOLLOWED_SHIP: f32 = 32.0;

/// How close ships have to be in order to transfer items without docking. They stop a lot closer than that, but both of
/// them might be moving in the meantime.
pub const ITEM_TRANSFER_RANGE: f32 = 48.0;

/// How far cargo is away from the center of a ship that has just dropped it. Both are visible that way.
pub const DISTANCE_TO_DROPPED_CARGO: f32 = 20.0;

/// How many out of 100 destroyed ships leave a wreck behind. The others only drop some of their cargo.
pub const WRECKS_PER_HUNDRED_SHIPS: u32 = 30;

/// How close ships have to get to the center of a wreck to attach it.
pub const TRACTOR_BEAM_RANGE: f32 = 12.0;

/// How fast tractor beams move a wreck, in units per tick. If it belongs to a ship, its speed is added to that.
pub const PULL_OF_TRACTOR_BEAM: f32 = 2.0;

/// How long it takes to attach a wreck to the tractor beam of a ship.
pub const SECONDS_TO_ATTACH_A_WRECK: u64 = 2;

/// Recycling modules pull in wrecks that are this close to the center of their station. That's three times as wide as the
/// station itself.
pub const TRACTOR_BEAM_RANGE_OF_STATIONS: f32 = 96.0;

/// How close ships get to the center of a station before they let go of a wreck. It's trailing behind them, so this needs to be
/// a lot less than the range of the station.
pub const DISTANCE_TO_DROP_WRECKS: f32 = TRACTOR_BEAM_RANGE_OF_STATIONS / 3.0;

/// How far wrecks are away from the center of a station while they're being taken apart, which is right next to it.
pub const DISTANCE_TO_RECYCLED_WRECKS: f32 = 32.0;

/// How much can be recovered from a wreck, as a percentage of all the materials the ship was built from.
pub const RECYCLABLE_PERCENTAGE: RangeInclusive<u32> = 10..=30;

/// How far leftover goods are away from the center of a gate that has just been opened from the other side. Same as above.
pub const DISTANCE_TO_LEFTOVERS_OF_GATE: f32 = 28.0;

/// Cargo ends up in a crate that's already there instead of a new one if it's this close.
pub const CARGO_CRATE_MERGE_DISTANCE: f32 = 32.0;

/// How long a shield has to go without a hit before it starts to recharge.
pub const SHIELD_RECHARGE_DELAY: Milliseconds = 10 * ONE_SECOND_IN_MILLISECONDS;
/// How long it takes from an empty to a full shield after that.
pub const SHIELD_RECHARGE_DURATION: Milliseconds = 20 * ONE_SECOND_IN_MILLISECONDS;

/// Every station has that many, even if there's nothing but a construction site.
pub const BASE_HULL_POINTS_OF_STATIONS: u32 = 20_000;

/// Every module adds hull points to its station. The longer it takes to build, the more it takes to destroy it.
pub const HULL_POINTS_PER_BUILD_POWER: u32 = 20;

/// How much of the materials and the time for a new ship it takes to repair one that's almost destroyed. The rest is less.
pub const REPAIR_COST_PERCENTAGE: u64 = 50;
/// Ships retreat if there's less left of their hull, unless their fleet has another limit.
pub const RETREAT_BELOW_HULL_PERCENTAGE: u32 = 30;
/// The limits players can choose for a fleet, in steps of [RETREAT_LIMIT_STEP].
pub const RETREAT_LIMITS: RangeInclusive<u32> = 10..=90;
pub const RETREAT_LIMIT_STEP: u32 = 10;
/// Guards who have nothing better to do get more ammunition if there's less left of what they usually have on board.
pub const RESTOCK_BELOW_AMMUNITION_PERCENTAGE: u32 = 50;
/// Nobody flies to a station that's only able to provide less than this share of the hull or the usual ammunition,
/// unless there isn't more missing. Otherwise, ships would be on their way all the time.
pub const WORTH_THE_TRIP_PERCENTAGE: u32 = 10;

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
    /// Everyone who comes out of an [EvilGate](crate::components::EvilGate), and the gate itself.
    pub const EVIL_COLOR: Color = Color::Srgba(bevy::color::palettes::css::CRIMSON);
}

pub const ONE_SECOND_IN_MILLISECONDS: Milliseconds = 1000;
pub const MILLISECONDS_PER_MINUTE: Milliseconds = 60 * ONE_SECOND_IN_MILLISECONDS;

pub const NEUTRAL_COLOR: Color = Color::Srgba(bevy::color::palettes::basic::SILVER);
