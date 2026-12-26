use crate::session_data::ship_configs::ship_configuration::{
    EngineStats, EngineTuning, ShipConfigurationComputedStats,
};
use crate::types::ship_role::DefaultShipRole;
use game_data::{
    RecipeElement, ShipHullData, ShipHullId, ShipHullManifest, ShipWeaponData, ShipWeaponId,
    ShipWeaponManifest,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// Everything players decide about when they design a ship.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ShipDesign {
    /// Also the name of all ships that look like this. Doesn't have to be unique.
    pub name: String,
    pub hull: ShipHullId,
    /// Everything that's attached to the hull. Not every slot has to be used.
    pub weapons: Vec<ShipWeaponId>,
    /// What new ships are going to do.
    pub role: DefaultShipRole,
}

/// Tells why nobody would be able to build a ship like this.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShipDesignError {
    NoName,
    UnknownHull(ShipHullId),
    UnknownWeapon(ShipWeaponId),
    NotEnoughSlots,
}

impl Display for ShipDesignError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoName => write!(f, "The ship doesn't have a name"),
            Self::UnknownHull(id) => write!(f, "There's no hull like {id:?}"),
            Self::UnknownWeapon(id) => write!(f, "There's no weapon like {id:?}"),
            Self::NotEnoughSlots => write!(f, "The hull doesn't have enough slots"),
        }
    }
}

impl ShipDesign {
    /// What a ship like this would be capable of, and what it takes to build it.
    pub fn compute_stats(
        &self,
        ship_hulls: &ShipHullManifest,
        ship_weapons: &ShipWeaponManifest,
    ) -> Result<ShipConfigurationComputedStats, ShipDesignError> {
        let hull = ship_hulls.get(&self.hull);
        let hull = hull.ok_or(ShipDesignError::UnknownHull(self.hull))?;
        if self.weapons.len() > hull.weapon_slots as usize {
            return Err(ShipDesignError::NotEnoughSlots);
        }
        let find_weapon = |id| {
            let weapon = ship_weapons.get(id);
            weapon.ok_or(ShipDesignError::UnknownWeapon(*id))
        };
        let weapons: Vec<_> = self
            .weapons
            .iter()
            .map(find_weapon)
            .collect::<Result<_, _>>()?;

        Ok(ShipConfigurationComputedStats {
            inventory_size: hull.inventory_size,
            build_time: hull.build_time,
            required_materials: Self::sum_materials(hull, &weapons),
            build_power: Self::sum_strength(&weapons, |x| x.build_power),
            asteroid_mining_amount: Self::sum_strength(&weapons, |x| x.asteroid_mining_strength),
            gas_harvesting_amount: Self::sum_strength(&weapons, |x| x.gas_harvesting_strength),
            engine: EngineStats::compute_from(hull, &EngineTuning::default()),
        })
    }

    /// The hull, and everything that's attached to it.
    fn sum_materials(hull: &ShipHullData, weapons: &[&ShipWeaponData]) -> Vec<RecipeElement> {
        let weapons = weapons.iter().flat_map(|x| &x.required_materials);
        let mut result = BTreeMap::<_, u32>::new();
        for material in hull.required_materials.iter().chain(weapons) {
            *result.entry(material.item_id).or_default() += material.amount;
        }
        result
            .into_iter()
            .map(|(item_id, amount)| RecipeElement { item_id, amount })
            .collect()
    }

    fn sum_strength<X, T>(items: &[&X], value_getter: T) -> Option<u32>
    where
        T: Fn(&&X) -> Option<u32>,
    {
        let result = items.iter().filter_map(value_getter).sum();
        if result > 0 { Some(result) } else { None }
    }
}
