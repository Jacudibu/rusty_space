use crate::components::{Generator, InstalledUpgrade, Owner, Sector, SectorContents};
use crate::types::entity_wrappers::SectorEntity;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With};
use game_data::{GeneratorUpgradeManifest, ItemId, UpgradeEffect};

/// Knows what the upgrades of generators do right now. Those which aren't running don't do anything.
#[derive(SystemParam)]
pub struct SectorUpgrades<'w, 's> {
    manifest: Res<'w, GeneratorUpgradeManifest>,
    sectors: Query<'w, 's, &'static SectorContents<Generator>>,
    owners: Query<'w, 's, (Entity, &'static Owner), With<Sector>>,
    generators: Query<'w, 's, &'static Generator>,
}

impl SectorUpgrades<'_, '_> {
    fn running(
        &self,
        sector: SectorEntity,
        effect: UpgradeEffect,
    ) -> impl Iterator<Item = &InstalledUpgrade> {
        let generators = self.sectors.get(sector.into()).into_iter();
        let generators = generators.flat_map(|x| x.iter());
        let generators = generators.filter_map(|x| self.generators.get(x.into()).ok());
        generators
            .flat_map(|x| &x.upgrades.installed)
            .filter(move |x| {
                let upgrade = self.manifest.get(&x.id);
                x.is_running() && upgrade.is_some_and(|x| x.effect == effect)
            })
    }

    fn bonus_of(&self, upgrade: &InstalledUpgrade) -> u32 {
        let data = self.manifest.get(&upgrade.id);
        data.map_or(0, |x| x.bonus(upgrade.amount))
    }

    /// For everything that's either on or off.
    pub fn is_active(&self, sector: SectorEntity, effect: UpgradeEffect) -> bool {
        self.running(sector, effect).next().is_some()
    }

    /// In percent, and 0 if there's no such upgrade.
    pub fn bonus(&self, sector: SectorEntity, effect: UpgradeEffect) -> u32 {
        self.running(sector, effect).map(|x| self.bonus_of(x)).sum()
    }

    /// Same as [Self::bonus], for everything that only helps whoever owns the sector.
    pub fn bonus_for(
        &self,
        faction: PersistentFactionId,
        sector: SectorEntity,
        effect: UpgradeEffect,
    ) -> u32 {
        let owner = self.owners.get(sector.into());
        match owner.is_ok_and(|(_, x)| x.faction_id == faction) {
            true => self.bonus(sector, effect),
            false => 0,
        }
    }

    /// All sectors where owners get this bonus. Faster than asking for every single ship.
    pub fn sectors_with(&self, effect: UpgradeEffect) -> EntityHashMap<(PersistentFactionId, u32)> {
        let sectors = self.owners.iter().map(|(entity, owner)| {
            let bonus = self.bonus(entity.into(), effect);
            (entity, (owner.faction_id, bonus))
        });
        sectors.filter(|(_, (_, bonus))| *bonus > 0).collect()
    }

    /// What other asteroids turn into, and how many of them, in percent.
    pub fn transmutation(&self, sector: SectorEntity) -> Option<(ItemId, u32)> {
        let mut upgrades = self.running(sector, UpgradeEffect::TransmuteAsteroids);
        upgrades.find_map(|x| Some((x.ore?, self.bonus_of(x))))
    }
}
