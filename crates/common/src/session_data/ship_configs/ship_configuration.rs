use crate::session_data::ShipConfigId;
use crate::session_data::ship_configs::gun_stats::GunStats;
use crate::session_data::ship_configs::ship_design::{ShipDesign, ShipDesignError};
use crate::simulation_time::Milliseconds;
use economy::CargoSpace;
use game_data::{
    AMMUNITION_ITEM_ID, ItemManifest, RecipeElement, ShipHullData, ShipHullManifest,
    ShipModuleManifest, ShipSize,
};

/// Defines the individual parts from which a ship is built.
///
/// Multiple ships can share the same configuration through their ID field.
#[derive(Clone)]
pub struct ShipConfiguration {
    pub id: ShipConfigId,
    pub design: ShipDesign,
    pub computed_stats: ShipConfigurationComputedStats,
}

impl ShipConfiguration {
    /// Fails if it's impossible to build something like this.
    pub fn new(
        id: ShipConfigId,
        design: ShipDesign,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<Self, ShipDesignError> {
        if design.name.trim().is_empty() {
            return Err(ShipDesignError::NoName);
        }
        let computed_stats = design.compute_stats(ship_hulls, ship_modules)?;
        Ok(Self {
            id,
            design,
            computed_stats,
        })
    }

    /// Whether this ship is any good for a fleet.
    #[must_use]
    pub fn is_armed(&self) -> bool {
        !self.computed_stats.guns.is_empty()
    }
}

/// The accumulated stats of everything that's part of a [ShipDesign]. Created by calling [ShipDesign::compute_stats].
#[derive(Clone)]
pub struct ShipConfigurationComputedStats {
    pub build_time: Milliseconds,
    /// The ship itself, without anything that's on board.
    pub building_materials: Vec<RecipeElement>,
    /// Everything a shipyard needs for this, including the ammunition.
    pub required_materials: Vec<RecipeElement>,
    pub size: ShipSize,
    pub cargo_space: CargoSpace,
    pub hull_points: u32,
    pub shield: u32,
    /// The hull and all modules, but no cargo.
    pub weight: u32,
    pub engine: EngineStats,
    /// In the order of their slots.
    pub guns: Vec<GunStats>,
    pub build_power: Option<u32>,
    pub asteroid_mining_amount: Option<u32>,
    pub gas_harvesting_amount: Option<u32>,
    /// Whether there's a tractor beam.
    pub can_tug_wrecks: bool,
}

impl ShipConfigurationComputedStats {
    /// Ammunition doesn't fit into any of the special bays.
    pub fn space_for_ammunition(&self, items: &ItemManifest) -> u32 {
        self.cargo_space.everything / items[AMMUNITION_ITEM_ID].size
    }

    /// What's left of the engine while the ship has to move something else as well. That's the same as if the additional
    /// weight was a part of it, see [EngineStats::compute_from].
    #[must_use]
    pub fn engine_with_load(&self, additional_weight: u32) -> EngineStats {
        let agility = self.weight as f32 / (self.weight + additional_weight) as f32;
        let engine = &self.engine;
        EngineStats {
            max_speed: engine.max_speed * agility.sqrt(),
            acceleration: engine.acceleration * agility,
            deceleration: engine.deceleration * agility,
            max_angular_speed: engine.max_angular_speed * agility,
            angular_acceleration: engine.angular_acceleration * agility,
        }
    }
}

#[derive(Clone)]
pub struct EngineStats {
    pub max_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,

    pub max_angular_speed: f32,
    pub angular_acceleration: f32,
}

impl EngineStats {
    /// Heavy ships are slower, but that's more noticeable while they accelerate or turn.
    ///
    /// # Arguments
    /// - `weight`: Everything, including the hull.
    /// - `engine_boost` and `turning_boost`: Additional percentages.
    pub fn compute_from(
        hull: &ShipHullData,
        weight: u32,
        engine_boost: u32,
        turning_boost: u32,
    ) -> Self {
        let base = &hull.maneuverability;
        let agility = hull.weight as f32 / weight as f32;
        let engine = 1.0 + engine_boost as f32 / 100.0;
        let turning = 1.0 + turning_boost as f32 / 100.0;
        Self {
            max_speed: base.max_speed * agility.sqrt() * engine,
            acceleration: base.acceleration * agility * engine,
            deceleration: base.deceleration * agility * engine,
            max_angular_speed: base.max_angular_speed * agility * turning,
            angular_acceleration: base.angular_acceleration * agility * turning,
        }
    }
}
