use crate::simulation_time::SimulationTimestamp;
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Component;
use game_data::{GeneratorUpgradeId, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Left behind by an ancient civilization that nobody understands. There's exactly one of these in every sector,
/// which is why it's identified by the coordinate of its sector.
///
/// Whoever supplies it with energy cells owns the sector. The generator and its sector always have the same
/// [Owner](crate::components::Owner), and neither of them has one for as long as the generator is dormant.
#[derive(Component)]
pub struct Generator {
    /// Whatever is left of the current energy cell is used up by then, and it needs the next one.
    /// That's in the past for generators which have been dormant for a while.
    pub cell_lasts_until: SimulationTimestamp,

    /// All factions whose traders deliver energy cells and goods for upgrades to this generator on their own.
    /// While it's running, that's either its owner or nobody. Anyone may be in here while it's dormant.
    pub suppliers: BTreeSet<PersistentFactionId>,

    pub upgrades: GeneratorUpgrades,
}

/// Everything that was added to a generator. They stay there if somebody else takes over the sector.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Hash)]
pub struct GeneratorUpgrades {
    /// In the order in which they were added, with a single entry for all of the same kind.
    pub installed: Vec<InstalledUpgrade>,

    /// Goods are used up one at a time, just like energy cells. This is when the next one is needed. There's nothing in here
    /// for goods that nobody needs right now.
    pub goods_last_until: BTreeMap<ItemId, SimulationTimestamp>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Hash)]
pub struct InstalledUpgrade {
    pub id: GeneratorUpgradeId,
    /// How many of them there are. Each of them takes up some space.
    pub amount: u32,
    /// What other asteroids turn into, if that's what the upgrade does.
    pub ore: Option<ItemId>,
    pub state: UpgradeState,
}

/// All upgrades of the same kind need the same goods, so they always start and stop together.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum UpgradeState {
    /// It was added a moment ago, and some of its goods have never been there.
    #[default]
    WaitingForGoods,
    Running,
    /// It ran out of something.
    Stopped,
}

impl GeneratorUpgrades {
    pub fn get(&self, id: &GeneratorUpgradeId) -> Option<&InstalledUpgrade> {
        self.installed.iter().find(|x| x.id == *id)
    }

    /// How many there are of all kinds.
    pub fn amount(&self) -> u32 {
        self.installed.iter().map(|x| x.amount).sum()
    }

    /// Whoever calls this should have asked [UpgradeRules](crate::upgrade_rules::UpgradeRules) first.
    pub fn add(&mut self, id: GeneratorUpgradeId, ore: Option<ItemId>) {
        match self.installed.iter_mut().find(|x| x.id == id) {
            Some(upgrade) => upgrade.amount += 1,
            None => self.installed.push(InstalledUpgrade {
                id,
                amount: 1,
                ore,
                state: UpgradeState::default(),
            }),
        }
    }

    /// Removes one of them. Does nothing if there aren't any.
    pub fn remove(&mut self, id: &GeneratorUpgradeId) {
        if let Some(upgrade) = self.installed.iter_mut().find(|x| x.id == *id) {
            upgrade.amount = upgrade.amount.saturating_sub(1);
        }
        self.installed.retain(|x| x.amount > 0);
    }
}

impl InstalledUpgrade {
    pub fn is_running(&self) -> bool {
        self.state == UpgradeState::Running
    }
}
