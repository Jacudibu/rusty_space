use crate::components::{IconError, ShipIcon};
use crate::session_data::ship_configs::gun_stats::GunStats;
use crate::session_data::ship_configs::ship_configuration::{
    EngineStats, ShipConfigurationComputedStats,
};
use crate::types::ship_role::DefaultShipRole;
use economy::CargoSpace;
use game_data::{
    AMMUNITION_ITEM_ID, ItemManifest, RecipeElement, ShipHullData, ShipHullId, ShipHullManifest,
    ShipModuleEffect, ShipModuleId, ShipModuleManifest, ShipModuleVersion, ShipSlot,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// Everything players decide about when they design a ship.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShipDesign {
    /// Also the name of all ships that look like this. Doesn't have to be unique.
    pub name: String,
    pub hull: ShipHullId,
    /// What's inside the slots of the hull, in the same order. Not every slot has to be used.
    pub modules: Vec<Option<ShipModuleId>>,
    /// How much of it new ships have on board.
    pub ammunition: u32,
    /// What new ships are going to do.
    pub role: DefaultShipRole,
    pub icon: ShipIcon,
}

/// Tells why nobody would be able to build a ship like this.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ShipDesignError {
    NoName,
    UnknownHull(ShipHullId),
    UnknownModule(ShipModuleId),
    /// It's either the wrong kind of slot, or the module doesn't exist in this size.
    WrongSlot(ShipModuleId),
    NotEnoughSlots,
    TooMuchAmmunition,
    InvalidIcon(IconError),
}

impl Display for ShipDesignError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoName => write!(f, "The ship doesn't have a name"),
            Self::UnknownHull(id) => write!(f, "There's no hull like {id:?}"),
            Self::UnknownModule(id) => write!(f, "There's no module like {id:?}"),
            Self::WrongSlot(id) => write!(f, "The slot doesn't fit the module {id:?}"),
            Self::TooMuchAmmunition => {
                write!(f, "There's not enough space for that much ammunition")
            }
            Self::InvalidIcon(error) => write!(f, "{error}"),
            Self::NotEnoughSlots => write!(f, "The hull doesn't have enough slots"),
        }
    }
}

impl ShipDesign {
    /// What a ship like this would be capable of, and what it takes to build it.
    pub fn compute_stats(
        &self,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<ShipConfigurationComputedStats, ShipDesignError> {
        let hull = ship_hulls.get(&self.hull);
        let hull = hull.ok_or(ShipDesignError::UnknownHull(self.hull))?;
        let modules = self.find_modules(hull, ship_modules)?;
        let guns = modules.iter();
        let guns = guns.filter_map(|(index, slot, module)| GunStats::new(*index, slot, module));
        let guns = guns.collect();
        let modules: Vec<_> = modules.into_iter().map(|(_, _, module)| module).collect();

        let mut cargo_space = CargoSpace::from(hull.inventory_size);
        let mut hull_points = hull.hull_points;
        let mut weight = hull.weight;
        let [mut mining, mut harvesting, mut build_power, mut shield] = [0; 4];
        let mut can_tug_wrecks = false;
        let [mut engine_boost, mut turning_boost] = [0; 2];
        for module in &modules {
            weight += module.weight;
            match module.effect {
                // There's nothing to add up, every gun fires on its own
                ShipModuleEffect::Gun { .. } => {}
                ShipModuleEffect::MineAsteroids(strength) => mining += strength,
                ShipModuleEffect::HarvestGas(strength) => harvesting += strength,
                ShipModuleEffect::Construct(strength) => build_power += strength,
                ShipModuleEffect::TugWrecks => can_tug_wrecks = true,
                ShipModuleEffect::Shield(strength) => shield += strength,
                ShipModuleEffect::Armor(strength) => hull_points += strength,
                ShipModuleEffect::Engine(percentage) => engine_boost += percentage,
                ShipModuleEffect::Thrusters(percentage) => turning_boost += percentage,
                ShipModuleEffect::Bay { kind, capacity } => *cargo_space.of_mut(kind) += capacity,
            }
        }

        let building_materials = Self::sum_materials(hull, &modules);
        let mut required_materials = building_materials.clone();
        if self.ammunition > 0 {
            required_materials.push(RecipeElement {
                item_id: AMMUNITION_ITEM_ID,
                amount: self.ammunition,
            });
        }

        let some_if_any = |strength| (strength > 0).then_some(strength);
        Ok(ShipConfigurationComputedStats {
            size: hull.ship_size,
            cargo_space,
            hull_points,
            shield,
            weight,
            build_time: hull.build_time,
            building_materials,
            required_materials,
            build_power: some_if_any(build_power),
            asteroid_mining_amount: some_if_any(mining),
            gas_harvesting_amount: some_if_any(harvesting),
            can_tug_wrecks,
            guns,
            engine: EngineStats::compute_from(hull, weight, engine_boost, turning_boost),
        })
    }

    /// The rest of the design that isn't covered by [Self::compute_stats], because it depends on the items, and on what icons may look like.
    pub fn check_items(
        &self,
        stats: &ShipConfigurationComputedStats,
        items: &ItemManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<(), ShipDesignError> {
        if self.ammunition > stats.space_for_ammunition(items) {
            return Err(ShipDesignError::TooMuchAmmunition);
        }
        self.icon
            .check(items, ship_modules)
            .map_err(ShipDesignError::InvalidIcon)
    }

    /// Everything that isn't an empty slot, together with its slot and the index of it.
    fn find_modules<'a>(
        &self,
        hull: &'a ShipHullData,
        ship_modules: &'a ShipModuleManifest,
    ) -> Result<Vec<(usize, &'a ShipSlot, &'a ShipModuleVersion)>, ShipDesignError> {
        let modules = self.modules.iter().enumerate();
        modules
            .filter_map(|(index, id)| Some((index, (*id)?)))
            .map(|(index, id)| {
                let module = ship_modules.get(&id);
                let module = module.ok_or(ShipDesignError::UnknownModule(id))?;
                let slot = hull
                    .slots
                    .get(index)
                    .ok_or(ShipDesignError::NotEnoughSlots)?;
                let version = module.version_for(slot);
                let version = version.ok_or(ShipDesignError::WrongSlot(id))?;
                Ok((index, slot, version))
            })
            .collect()
    }

    /// The hull, and everything that's attached to it.
    fn sum_materials(hull: &ShipHullData, modules: &[&ShipModuleVersion]) -> Vec<RecipeElement> {
        let modules = modules.iter().flat_map(|x| &x.required_materials);
        let mut result = BTreeMap::<_, u32>::new();
        for material in hull.required_materials.iter().chain(modules) {
            *result.entry(material.item_id).or_default() += material.amount;
        }
        result
            .into_iter()
            .map(|(item_id, amount)| RecipeElement { item_id, amount })
            .collect()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::World;
    use game_data::{CARGO_BAY_ID, GameData, ORE_BAY_ID, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID};
    use std::path::Path;

    const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");
    const LASER: Option<ShipModuleId> = Some(ORE_MINING_LASER_ID);
    const SHIELD: Option<ShipModuleId> = Some(ShipModuleId::from_name("shield_generator"));
    const ARMOR: Option<ShipModuleId> = Some(ShipModuleId::from_name("armor_plating"));
    const BOOSTER: Option<ShipModuleId> = Some(ShipModuleId::from_name("engine_booster"));
    const THRUSTERS: Option<ShipModuleId> = Some(ShipModuleId::from_name("thrusters"));

    fn stats_of_miner(modules: &[Option<ShipModuleId>]) -> ShipConfigurationComputedStats {
        let mut world = World::new();
        GameData::load(Path::new(GAME_DATA_DIRECTORY), &mut world).unwrap();
        let design = ShipDesign {
            name: "Miner".to_string(),
            hull: SHIP_HULL_MINER_ID,
            modules: modules.to_vec(),
            ammunition: 0,
            role: DefaultShipRole::MineClosestOre,
            icon: ShipIcon::default(),
        };
        let stats = design.compute_stats(world.resource(), world.resource());
        stats.unwrap()
    }

    #[test]
    fn effects_are_added_up() {
        let empty = stats_of_miner(&[]);
        let full = stats_of_miner(&[LASER, LASER, SHIELD, SHIELD]);
        assert_eq!(None, empty.asteroid_mining_amount);
        assert_eq!(Some(20), full.asteroid_mining_amount);
        assert_eq!((0, 400), (empty.shield, full.shield));
        assert_eq!(empty.hull_points, full.hull_points);

        let armor = stats_of_miner(&[None, None, ARMOR, ARMOR]);
        assert_eq!(empty.hull_points + 500, armor.hull_points);

        let bays = [Some(CARGO_BAY_ID), Some(ORE_BAY_ID)];
        let bays = stats_of_miner(&[None, None, bays[0], bays[1]]).cargo_space;
        let expected = CargoSpace {
            everything: empty.cargo_space.everything + 40,
            ore: 120,
            gas: 0,
        };
        assert_eq!(expected, bays);
    }

    #[test]
    fn heavy_ships_are_slower() {
        let empty = stats_of_miner(&[]).engine;
        let armor = stats_of_miner(&[None, None, ARMOR]).engine;
        assert!(armor.max_speed < empty.max_speed);
        assert!(armor.acceleration < empty.acceleration);
        assert!(armor.max_angular_speed < empty.max_angular_speed);

        let booster = stats_of_miner(&[None, None, BOOSTER]).engine;
        assert!(booster.max_speed > empty.max_speed);
        assert!(booster.acceleration > empty.acceleration);
        assert!(booster.max_angular_speed < empty.max_angular_speed);

        let thrusters = stats_of_miner(&[None, None, THRUSTERS]).engine;
        assert!(thrusters.max_speed < empty.max_speed);
        assert!(thrusters.max_angular_speed > empty.max_angular_speed);
        assert!(thrusters.angular_acceleration > empty.angular_acceleration);
    }

    /// It doesn't matter whether the weight is a part of the ship or not.
    #[test]
    fn loads_are_as_heavy_as_modules() {
        let empty = stats_of_miner(&[]);
        let armor = stats_of_miner(&[None, None, ARMOR]);
        let loaded = empty.engine_with_load(armor.weight - empty.weight);
        for (expected, actual) in [
            (armor.engine.max_speed, loaded.max_speed),
            (armor.engine.acceleration, loaded.acceleration),
            (armor.engine.max_angular_speed, loaded.max_angular_speed),
        ] {
            assert!((expected - actual).abs() < 0.001, "{expected} {actual}");
        }
        assert_eq!(empty.engine.max_speed, empty.engine_with_load(0).max_speed);
    }
}
