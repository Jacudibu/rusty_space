use crate::session_data::ShipConfigId;
use crate::session_data::ship_configs::ship_design::{ShipDesign, ShipDesignError};
use crate::simulation_time::Milliseconds;
use game_data::{RecipeElement, ShipHullData, ShipHullManifest, ShipWeaponManifest};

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
        ship_weapons: &ShipWeaponManifest,
    ) -> Result<Self, ShipDesignError> {
        if design.name.trim().is_empty() {
            return Err(ShipDesignError::NoName);
        }
        let computed_stats = design.compute_stats(ship_hulls, ship_weapons)?;
        Ok(Self {
            id,
            design,
            computed_stats,
        })
    }
}

/// The accumulated stats of everything that's part of a [ShipDesign]. Created by calling [ShipDesign::compute_stats].
#[derive(Clone)]
pub struct ShipConfigurationComputedStats {
    pub build_time: Milliseconds,
    pub required_materials: Vec<RecipeElement>,
    pub inventory_size: u32,
    pub engine: EngineStats,
    pub build_power: Option<u32>,
    pub asteroid_mining_amount: Option<u32>,
    pub gas_harvesting_amount: Option<u32>,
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
    pub fn compute_from(hull: &ShipHullData, tuning: &EngineTuning) -> Self {
        Self {
            max_speed: hull.maneuverability.max_speed
                * Self::tuning_value_to_multiplier(tuning.max_speed),
            acceleration: hull.maneuverability.acceleration
                * Self::tuning_value_to_multiplier(tuning.acceleration),
            deceleration: hull.maneuverability.deceleration
                * Self::tuning_value_to_multiplier(tuning.acceleration),
            max_angular_speed: hull.maneuverability.max_angular_speed
                * Self::tuning_value_to_multiplier(tuning.turning),
            angular_acceleration: hull.maneuverability.angular_acceleration
                * Self::tuning_value_to_multiplier(tuning.turning),
        }
    }

    /// `value` should be in [0, 6].
    ///
    /// ## Returns
    /// `value` scaled to [0.9, 1.1].
    fn tuning_value_to_multiplier(value: u8) -> f32 {
        0.9 + (value as f32 / 6.0) * 0.2
    }
}

/// Players aren't able to change this yet, so it's always the same.
pub struct EngineTuning {
    pub acceleration: u8,
    pub max_speed: u8,
    pub turning: u8,
}

impl Default for EngineTuning {
    fn default() -> Self {
        Self {
            turning: 6,
            max_speed: 6,
            acceleration: 6,
        }
    }
}

mod test {
    #[allow(unused)] // No clue why it complains about this...?
    use super::EngineStats;

    #[test]
    fn tuning_value_to_multiplier() {
        assert_eq!(0.9, EngineStats::tuning_value_to_multiplier(0));
        assert_eq!(1.0, EngineStats::tuning_value_to_multiplier(3));
        assert_eq!(1.1, EngineStats::tuning_value_to_multiplier(6));
    }
}
