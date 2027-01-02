use crate::components::ShipIcon;
use crate::session_data::ShipConfigId;
use crate::session_data::ship_configs::ship_design::ShipDesign;
use crate::types::persistent_entity_id::PersistentFactionId;
use crate::types::ship_role::ShipRole;
use game_data::{ShipHullId, ShipModuleId};
use rand::{Rng, RngExt};

/// One of the ships that come out of an [EvilGate](crate::components::EvilGate).
///
/// Nobody ever brings them any ammunition, so all of them need at least one gun that works without.
pub struct EvilShip {
    name: &'static str,
    hull: &'static str,
    /// One for every slot.
    modules: &'static [&'static str],
    ammunition: u32,
    /// How likely it is compared to all others.
    weight: u32,
}

pub const EVIL_SHIPS: [EvilShip; 4] = [
    EvilShip {
        name: "Evil Fighter",
        hull: "ship_hull_fighter",
        modules: &["beam", "kinetic_gun", "shield_generator"],
        ammunition: 100,
        weight: 50,
    },
    EvilShip {
        name: "Evil Bomber",
        hull: "ship_hull_fighter",
        modules: &["missile_launcher", "beam", "thrusters"],
        ammunition: 80,
        weight: 20,
    },
    EvilShip {
        name: "Evil Frigate",
        hull: "ship_hull_frigate",
        modules: &[
            "beam",
            "kinetic_gun",
            "kinetic_gun",
            "shield_generator",
            "armor_plating",
        ],
        ammunition: 300,
        weight: 20,
    },
    EvilShip {
        name: "Evil Destroyer",
        hull: "ship_hull_destroyer",
        modules: &[
            "missile_launcher",
            "beam",
            "beam",
            "beam",
            "kinetic_gun",
            "kinetic_gun",
            "shield_generator",
            "shield_generator",
            "armor_plating",
            "armor_plating",
        ],
        ammunition: 2_400,
        weight: 10,
    },
];

impl EvilShip {
    #[must_use]
    pub fn choose(rng: &mut impl Rng) -> &'static Self {
        let mut number = rng.random_range(0..EVIL_SHIPS.iter().map(|x| x.weight).sum());
        for ship in &EVIL_SHIPS {
            if number < ship.weight {
                return ship;
            }
            number -= ship.weight;
        }
        unreachable!("The number is always below the sum of all weights")
    }

    #[must_use]
    pub fn config_id(&self, faction: PersistentFactionId) -> ShipConfigId {
        ShipConfigId::from_name(&format!("{}_of_faction_{faction}", self.name))
    }

    pub(super) fn design(&self) -> ShipDesign {
        let modules = self.modules.iter();
        ShipDesign {
            name: self.name.into(),
            hull: ShipHullId::from_name(self.hull),
            modules: modules.map(|x| Some(ShipModuleId::from_name(x))).collect(),
            ammunition: self.ammunition,
            role: ShipRole::Guard.into(),
            icon: ShipIcon::default(),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::session_data::ShipConfigurationManifest;
    use crate::types::persistent_entity_id::PersistentShipId;
    use crate::types::universe_seed::{RandomNumbersFor, UniverseSeed};
    use bevy::prelude::World;
    use game_data::GameData;
    use std::path::Path;

    #[test]
    fn all_of_them_can_fight_without_ammunition() {
        let mut world = World::new();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
        GameData::load(&data, &mut world).unwrap();
        let faction = PersistentFactionId::next();
        let mut templates = ShipConfigurationManifest::default();
        templates.add_evil_ships(faction, world.resource(), world.resource());

        for ship in &EVIL_SHIPS {
            let configuration = templates.get_by_id(&ship.config_id(faction)).unwrap();
            let stats = &configuration.computed_stats;
            assert!(
                stats.guns.iter().any(|x| x.ammunition == 0),
                "{}",
                ship.name
            );
            let design = &configuration.design;
            let result = design.check_items(stats, world.resource(), world.resource());
            assert!(result.is_ok(), "{}: {result:?}", ship.name);
        }
    }

    #[test]
    fn every_kind_of_ship_appears_sooner_or_later() {
        let seed = UniverseSeed::from_seed(42);
        let mut amounts = [0; EVIL_SHIPS.len()];
        for _ in 0..200 {
            let mut rng = seed.for_ship(PersistentShipId::next(), RandomNumbersFor::EvilShips);
            let name = EvilShip::choose(&mut rng).name;
            let index = EVIL_SHIPS.iter().position(|x| x.name == name);
            amounts[index.unwrap()] += 1;
        }
        assert!(amounts.iter().all(|x| *x > 0), "{amounts:?}");
        assert_eq!(amounts.iter().max(), amounts.first());
    }
}
