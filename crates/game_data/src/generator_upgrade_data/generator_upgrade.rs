use crate::ItemId;
use crate::manifest::ManifestEntry;
use crate::serde_ids::id_from_name;
use serde::{Deserialize, Deserializer};
use std::path::PathBuf;

/// Something that can be added to the generator of a sector, and does its job for as long as it gets enough goods.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratorUpgradeData {
    /// User Facing name thingy
    pub name: String,
    pub description: String,
    pub icon: PathBuf,
    pub place: UpgradePlace,
    pub effect: UpgradeEffect,
    /// How strong the effect is for one of them, for two, and so on. All of these are totals in percent.
    /// It can't be added more often than that. Empty if there's nothing to increase, so it can only be added once.
    #[serde(default)]
    pub bonuses: Vec<u32>,
    /// What makes it more expensive.
    #[serde(default)]
    pub costs_increase_with: UpgradeCostFactor,
    /// What it needs every minute.
    pub goods: Vec<UpgradeGoods>,
}

/// The sectors in which an upgrade does something.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UpgradePlace {
    AsteroidField,
    StarSystem,
    Everywhere,
}

/// What an upgrade does.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum UpgradeEffect {
    /// There aren't any asteroids for as long as it's running. Can't be combined with anything that needs some.
    RemoveAsteroids,
    /// How much more ore there is in every asteroid that enters the sector.
    OreInAsteroids,
    /// How many of the asteroids that enter the sector turn into the ore that was chosen by the player.
    TransmuteAsteroids,
    /// Everything stays where it is instead of moving around the star.
    StopOrbits,
    /// How much faster everything gets built on planets.
    PlanetBuildPower,
    /// How much faster stations and colonies are.
    ProductionSpeed,
    /// How much more the generator is able to store.
    GeneratorStorage,
    /// How much less damage ships and stations of the owner take.
    DamageReduction,
    /// How much more damage ships and stations of the owner deal.
    Damage,
    /// How much faster ships of the owner are.
    ShipSpeed,
    /// How many additional ships may dock, undock or harvest at the same time.
    DockingSlots,
}

impl UpgradeEffect {
    /// Whether it wouldn't do anything without asteroids.
    pub fn needs_asteroids(&self) -> bool {
        matches!(self, Self::OreInAsteroids | Self::TransmuteAsteroids)
    }
}

/// What has to be built inside the sector to make an upgrade more expensive, no matter who owns it.
#[derive(Deserialize, Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum UpgradeCostFactor {
    #[default]
    StationModules,
    PlanetBuildings,
    StationModulesAndPlanetBuildings,
}

/// How much an upgrade needs of a single item every minute.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UpgradeGoods {
    #[serde(rename = "item", deserialize_with = "id_from_name")]
    pub item_id: ItemId,
    /// The amount that's always needed, in hundredths. Floating point numbers would round up too early from time to time.
    #[serde(deserialize_with = "hundredths")]
    pub base: u32,
    /// What's added for everything that counts as [UpgradeCostFactor], in hundredths as well.
    #[serde(default, deserialize_with = "hundredths")]
    pub increase: u32,
}

impl UpgradeGoods {
    /// What a number of the same upgrades needs every minute. They share whatever is left after rounding up.
    #[must_use]
    pub fn per_minute(&self, upgrades: u32, modules: u32) -> u32 {
        let single = u64::from(self.base) + u64::from(self.increase) * u64::from(modules);
        let total = (u64::from(upgrades) * single).div_ceil(100);
        u32::try_from(total).unwrap_or(u32::MAX)
    }
}

fn hundredths<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = f32::deserialize(deserializer)?;
    // Negative values end up as 0
    Ok((value * 100.0).round() as u32)
}

impl GeneratorUpgradeData {
    /// How often it can be added to the same generator.
    pub fn max_amount(&self) -> u32 {
        (self.bonuses.len() as u32).max(1)
    }

    /// The total bonus of that many of them, in percent. There's nothing to gain beyond [Self::max_amount].
    pub fn bonus(&self, amount: u32) -> u32 {
        let index = (amount as usize).min(self.bonuses.len()).checked_sub(1);
        index.map_or(0, |x| self.bonuses[x])
    }
}

impl ManifestEntry for GeneratorUpgradeData {
    const DIRECTORY: &'static str = "generator_upgrades";
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ENERGY_CELL_ITEM_ID;
    use rstest::rstest;

    #[rstest]
    #[case::only_the_sector(1, 0, 2)]
    #[case::rounded_up(1, 1, 3)]
    #[case::exact(1, 30, 8)]
    #[case::rounded_together(2, 1, 5)]
    #[case::three(3, 10, 12)]
    fn per_minute(#[case] upgrades: u32, #[case] modules: u32, #[case] expected: u32) {
        let goods = UpgradeGoods {
            item_id: ENERGY_CELL_ITEM_ID,
            base: 200,
            increase: 20,
        };
        assert_eq!(expected, goods.per_minute(upgrades, modules));
    }

    #[test]
    fn numbers_from_files_stay_exact() {
        let goods: UpgradeGoods =
            ron::from_str("(item: \"energy_cell_item\", base: 1, increase: 0.1)").unwrap();
        assert_eq!((100, 10), (goods.base, goods.increase));
        assert_eq!(2, goods.per_minute(1, 10));
    }
}
