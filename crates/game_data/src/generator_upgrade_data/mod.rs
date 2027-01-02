mod generator_upgrade;

use crate::{Id, Manifest};
pub use generator_upgrade::{
    GeneratorUpgradeData, UpgradeCostFactor, UpgradeEffect, UpgradeGoods, UpgradePlace,
};

pub type GeneratorUpgradeId = Id<GeneratorUpgradeData>;

/// Contains all parsed Generator Upgrades.
pub type GeneratorUpgradeManifest = Manifest<GeneratorUpgradeData>;
