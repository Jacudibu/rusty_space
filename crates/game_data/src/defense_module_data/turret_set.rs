use crate::serde_ids::id_from_name;
use crate::{ShipModuleEffect, ShipModuleId, ShipModuleManifest, ShipSize};
use serde::Deserialize;

/// The weapon of a ship, mounted several times on something that doesn't move. Everything else about it depends on the weapon.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TurretSet {
    #[serde(deserialize_with = "id_from_name")]
    pub weapon: ShipModuleId,
    #[serde(default)]
    pub small: u32,
    #[serde(default)]
    pub medium: u32,
    #[serde(default)]
    pub large: u32,
}

impl TurretSet {
    /// How many there are of each size, without those that don't exist.
    pub fn amounts(&self) -> impl Iterator<Item = (ShipSize, u32)> + use<> {
        let amounts = [
            (ShipSize::S, self.small),
            (ShipSize::M, self.medium),
            (ShipSize::L, self.large),
        ];
        amounts.into_iter().filter(|(_, amount)| *amount > 0)
    }

    /// How much all of them are able to do within a minute, as long as their target neither has a shield nor any other
    /// strengths and weaknesses.
    #[must_use]
    pub fn damage_per_minute(&self, weapons: &ShipModuleManifest) -> f32 {
        const MILLISECONDS_PER_MINUTE: f32 = 60_000.0;
        let weapon = weapons.get(&self.weapon);
        let of_size =
            self.amounts()
                .filter_map(|(size, amount)| match weapon?.sizes.get(&size)?.effect {
                    ShipModuleEffect::Gun {
                        damage, cooldown, ..
                    } => Some((damage * amount) as f32 * MILLISECONDS_PER_MINUTE / cooldown as f32),
                    _ => None,
                });
        of_size.sum()
    }
}
