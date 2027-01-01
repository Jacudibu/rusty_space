use crate::manifest::ManifestEntry;
use crate::ship_slot::{ShipSlot, ShipSlotKind};
use crate::{Milliseconds, RecipeElement, ShipSize};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Something that fits into the slots of a ship.
#[derive(Deserialize)]
#[serde(try_from = "ShipModuleFile")]
pub struct ShipModuleData {
    /// What it's called inside the game.
    pub name: String,
    /// The path of its image.
    pub icon: PathBuf,
    /// It can be used in any of these.
    pub fits: Vec<ShipSlotKind>,
    /// Slots only take modules of exactly their own size, and not every module exists in all of them.
    pub sizes: BTreeMap<ShipSize, ShipModuleVersion>,
}

/// What a module looks like in one specific size.
pub struct ShipModuleVersion {
    pub effect: ShipModuleEffect,
    /// Slows down the ship.
    pub weight: u32,
    /// Bill of materials required to build this.
    pub required_materials: Vec<RecipeElement>,
}

/// What a module does for its ship. The effects of all modules are added up.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShipModuleEffect {
    Gun {
        kind: GunKind,
        /// How much a single shot does.
        damage: u32,
        range: u32,
        /// The time between two shots.
        cooldown: Milliseconds,
        /// How much a single shot uses up.
        ammunition: u32,
    },
    /// How much ore per second this mines.
    MineAsteroids(u32),
    /// How much gas per second this harvests.
    HarvestGas(u32),
    /// The build power.
    Construct(u32),
    /// Tugs the wrecks of other ships. It either works or it doesn't.
    TugWrecks,
    /// The capacity of the shield.
    Shield(u32),
    /// Additional hull points.
    Armor(u32),
    /// Percentage by which the ship gets faster, and how much faster it accelerates.
    Engine(u32),
    /// Percentage by which the ship turns faster.
    Thrusters(u32),
    /// Additional space for cargo.
    Bay { kind: BayKind, capacity: u32 },
}

#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GunKind {
    Beam,
    Kinetic,
    Explosive,
}

/// What fits into a cargo bay.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BayKind {
    Everything,
    Ore,
    Gas,
}

impl ManifestEntry for ShipModuleData {
    const DIRECTORY: &'static str = "ship_modules";
}

impl ShipModuleData {
    /// What this looks like inside the given slot, if it fits.
    #[must_use]
    pub fn version_for(&self, slot: &ShipSlot) -> Option<&ShipModuleVersion> {
        let is_right_kind = self.fits.contains(&slot.kind.into());
        is_right_kind.then(|| self.sizes.get(&slot.size)).flatten()
    }
}

/// The file only mentions the kind of effect once, and all of its numbers are next to each other.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipModuleFile {
    name: String,
    icon: PathBuf,
    fits: Vec<ShipSlotKind>,
    effect: EffectKind,
    sizes: BTreeMap<ShipSize, VersionInFile>,
}

#[derive(Deserialize, Copy, Clone)]
#[serde(deny_unknown_fields)]
enum EffectKind {
    Gun {
        #[serde(rename = "type")]
        kind: GunKind,
    },
    MineAsteroids,
    HarvestGas,
    Construct,
    TugWrecks,
    Shield,
    Armor,
    Engine,
    Thrusters,
    Bay {
        takes: BayKind,
    },
}

/// Which of the optional ones are needed depends on the effect.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VersionInFile {
    weight: u32,
    required_materials: Vec<RecipeElement>,

    #[serde(default, deserialize_with = "number")]
    damage: Option<u32>,
    #[serde(default, deserialize_with = "number")]
    range: Option<u32>,
    #[serde(default, deserialize_with = "number")]
    cooldown: Option<u32>,
    #[serde(default, deserialize_with = "number")]
    ammunition: Option<u32>,
    #[serde(default, deserialize_with = "number")]
    capacity: Option<u32>,
    #[serde(default, deserialize_with = "number")]
    strength: Option<u32>,
}

/// Otherwise, all of them would have to be written as `Some(10)`.
fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(deserializer).map(Some)
}

/// Removes a value, so it's possible to tell whether there's anything left that makes no sense.
fn take(value: &mut Option<u32>, name: &str) -> Result<u32, String> {
    let value = value.take();
    value.ok_or_else(|| format!("Every size of this module needs `{name}`"))
}

impl VersionInFile {
    fn parse(mut self, kind: EffectKind) -> Result<ShipModuleVersion, String> {
        let effect = match kind {
            EffectKind::Gun { kind } => ShipModuleEffect::Gun {
                kind,
                damage: take(&mut self.damage, "damage")?,
                range: take(&mut self.range, "range")?,
                cooldown: take(&mut self.cooldown, "cooldown")?.into(),
                ammunition: take(&mut self.ammunition, "ammunition")?,
            },
            EffectKind::Bay { takes } => ShipModuleEffect::Bay {
                kind: takes,
                capacity: take(&mut self.capacity, "capacity")?,
            },
            EffectKind::TugWrecks => ShipModuleEffect::TugWrecks,
            kind => {
                let strength = take(&mut self.strength, "strength")?;
                match kind {
                    EffectKind::MineAsteroids => ShipModuleEffect::MineAsteroids(strength),
                    EffectKind::HarvestGas => ShipModuleEffect::HarvestGas(strength),
                    EffectKind::Construct => ShipModuleEffect::Construct(strength),
                    EffectKind::Shield => ShipModuleEffect::Shield(strength),
                    EffectKind::Armor => ShipModuleEffect::Armor(strength),
                    EffectKind::Engine => ShipModuleEffect::Engine(strength),
                    EffectKind::Thrusters => ShipModuleEffect::Thrusters(strength),
                    EffectKind::Gun { .. } | EffectKind::Bay { .. } | EffectKind::TugWrecks => {
                        unreachable!()
                    }
                }
            }
        };

        let leftovers = [
            (self.damage.is_some(), "damage"),
            (self.range.is_some(), "range"),
            (self.cooldown.is_some(), "cooldown"),
            (self.ammunition.is_some(), "ammunition"),
            (self.capacity.is_some(), "capacity"),
            (self.strength.is_some(), "strength"),
        ];
        if let Some((_, name)) = leftovers.iter().find(|(is_left, _)| *is_left) {
            return Err(format!("`{name}` has no meaning for this kind of module"));
        }

        Ok(ShipModuleVersion {
            effect,
            weight: self.weight,
            required_materials: self.required_materials,
        })
    }
}

impl TryFrom<ShipModuleFile> for ShipModuleData {
    type Error = String;

    fn try_from(file: ShipModuleFile) -> Result<Self, Self::Error> {
        let sizes = file.sizes.into_iter();
        let sizes = sizes.map(|(size, version)| Ok((size, version.parse(file.effect)?)));
        Ok(Self {
            name: file.name,
            icon: file.icon,
            fits: file.fits,
            sizes: sizes.collect::<Result<_, String>>()?,
        })
    }
}
