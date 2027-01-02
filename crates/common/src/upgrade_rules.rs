use crate::components::{GeneratorUpgrades, SectorWithAsteroids, SectorWithCelestials};
use crate::constants::MAX_GENERATOR_UPGRADES;
use crate::types::entity_wrappers::SectorEntity;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, Res, With};
use game_data::{
    GeneratorUpgradeId, GeneratorUpgradeManifest, ItemId, UpgradeEffect, UpgradePlace,
};
use std::fmt::{Display, Formatter};

/// Knows which upgrades can be added to which generator.
#[derive(SystemParam)]
pub struct UpgradeRules<'w, 's> {
    pub upgrades: Res<'w, GeneratorUpgradeManifest>,
    asteroid_fields: Query<'w, 's, &'static SectorWithAsteroids>,
    star_systems: Query<'w, 's, (), With<SectorWithCelestials>>,
}

/// Why an upgrade can't be added.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UpgradeError {
    DoesNotExist,
    GeneratorIsFull,
    AlreadyAdded,
    NoAsteroidField,
    NoStar,
    /// Some other upgrade gets rid of them.
    NoAsteroidsLeft,
    OtherUpgradeNeedsAsteroids,
    /// It has to be one that's already inside the sector, and the same one for the entire sector.
    WrongOre,
}

impl Display for UpgradeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DoesNotExist => "Unknown upgrade",
            Self::GeneratorIsFull => "No space left",
            Self::AlreadyAdded => "Already added",
            Self::NoAsteroidField => "No asteroid field",
            Self::NoStar => "No star",
            Self::NoAsteroidsLeft => "No asteroids left",
            Self::OtherUpgradeNeedsAsteroids => "Other upgrade needs asteroids",
            Self::WrongOre => "Needs an ore of this sector",
        })
    }
}

impl UpgradeRules<'_, '_> {
    /// Whether one more of them can be added. Doesn't care about the owner, or about which ore somebody has chosen.
    pub fn check(
        &self,
        sector: SectorEntity,
        installed: &GeneratorUpgrades,
        id: &GeneratorUpgradeId,
    ) -> Result<(), UpgradeError> {
        let upgrade = self.upgrades.get(id).ok_or(UpgradeError::DoesNotExist)?;
        match upgrade.place {
            UpgradePlace::AsteroidField if !self.asteroid_fields.contains(sector.into()) => {
                return Err(UpgradeError::NoAsteroidField);
            }
            UpgradePlace::StarSystem if !self.star_systems.contains(sector.into()) => {
                return Err(UpgradeError::NoStar);
            }
            _ => {}
        }

        let mut others = installed.installed.iter().filter(|x| x.id != *id);
        let mut is_any_other = |condition: fn(&UpgradeEffect) -> bool| {
            let effect = |x: &GeneratorUpgradeId| self.upgrades.get(x).map(|x| x.effect);
            others.any(|x| effect(&x.id).is_some_and(|x| condition(&x)))
        };
        if upgrade.effect.needs_asteroids()
            && is_any_other(|x| *x == UpgradeEffect::RemoveAsteroids)
        {
            return Err(UpgradeError::NoAsteroidsLeft);
        }
        if upgrade.effect == UpgradeEffect::RemoveAsteroids
            && is_any_other(UpgradeEffect::needs_asteroids)
        {
            return Err(UpgradeError::OtherUpgradeNeedsAsteroids);
        }

        let amount = installed.get(id).map_or(0, |x| x.amount);
        if amount >= upgrade.max_amount() {
            return Err(UpgradeError::AlreadyAdded);
        }
        if installed.amount() >= MAX_GENERATOR_UPGRADES {
            return Err(UpgradeError::GeneratorIsFull);
        }
        Ok(())
    }

    /// Needs to be some ore for upgrades which transmute asteroids, and None for all the others.
    pub fn check_ore(
        &self,
        sector: SectorEntity,
        installed: &GeneratorUpgrades,
        id: &GeneratorUpgradeId,
        ore: Option<ItemId>,
    ) -> Result<(), UpgradeError> {
        let effect = self.upgrades.get(id).map(|x| x.effect);
        let is_valid = match (effect, ore) {
            (Some(UpgradeEffect::TransmuteAsteroids), Some(ore)) => {
                let previous = installed.get(id).and_then(|x| x.ore);
                self.ores_of(sector).contains(&ore) && previous.is_none_or(|x| x == ore)
            }
            (Some(UpgradeEffect::TransmuteAsteroids), None) => false,
            (_, ore) => ore.is_none(),
        };
        is_valid.then_some(()).ok_or(UpgradeError::WrongOre)
    }

    /// Everything that other asteroids could turn into.
    pub fn ores_of(&self, sector: SectorEntity) -> &[ItemId] {
        let field = self.asteroid_fields.get(sector.into());
        field.map_or(&[], |x| x.asteroid_types())
    }
}
