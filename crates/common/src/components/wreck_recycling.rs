use crate::simulation_time::SimulationTimestamp;
use bevy::prelude::Component;
use game_data::{ItemId, RecyclingModuleId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// All the wrecks a station is taking apart. The modules that do this are part of the
/// [StationExtensions](super::StationExtensions), and wrecks just have to wait if there aren't any.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WreckRecycling {
    /// Whatever can still be recovered from each of the wrecks. They are taken apart one after another.
    pub wrecks: VecDeque<BTreeMap<ItemId, u32>>,
    /// What the modules are working on right now.
    pub runs: Vec<RecyclingRun>,
}

/// A few items which are currently being extracted from a wreck.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecyclingRun {
    pub module: RecyclingModuleId,
    pub finished_at: SimulationTimestamp,
    /// If there's not enough space for these, whatever is left has to wait and keeps on blocking the module.
    pub items: BTreeMap<ItemId, u32>,
}

impl WreckRecycling {
    pub fn is_idle(&self) -> bool {
        self.wrecks.is_empty() && self.runs.is_empty()
    }

    /// How many modules of this kind are busy.
    pub fn running(&self, module: &RecyclingModuleId) -> usize {
        self.runs.iter().filter(|x| x.module == *module).count()
    }

    /// Adds another wreck, unless there's nothing left to recover from it.
    pub fn add_wreck(&mut self, items: BTreeMap<ItemId, u32>) {
        if !items.is_empty() {
            self.wrecks.push_back(items);
        }
    }

    /// Takes up to this many items from the first wreck.
    pub fn take_items(&mut self, mut amount: u32) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::new();
        let Some(wreck) = self.wrecks.front_mut() else {
            return result;
        };
        while amount > 0
            && let Some(mut entry) = wreck.first_entry()
        {
            let taken = amount.min(*entry.get());
            result.insert(*entry.key(), taken);
            amount -= taken;
            *entry.get_mut() -= taken;
            if *entry.get() == 0 {
                entry.remove();
            }
        }
        if wreck.is_empty() {
            self.wrecks.pop_front();
        }
        result
    }

    /// Everything that hasn't made it into the storage yet.
    pub fn remaining_items(&self) -> u32 {
        let of_runs = self.runs.iter().map(|x| &x.items);
        let items = self.wrecks.iter().chain(of_runs).flat_map(|x| x.values());
        items.sum()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{REFINED_METALS_ITEM_ID, WAFER_ITEM_ID};

    #[test]
    fn wrecks_are_taken_apart_one_after_another() {
        let mut recycling = WreckRecycling::default();
        recycling.add_wreck(BTreeMap::new());
        recycling.add_wreck([(REFINED_METALS_ITEM_ID, 15), (WAFER_ITEM_ID, 10)].into());
        recycling.add_wreck([(WAFER_ITEM_ID, 5)].into());
        assert_eq!(2, recycling.wrecks.len());
        assert_eq!(30, recycling.remaining_items());

        let amount = |items: BTreeMap<_, u32>| items.values().sum::<u32>();
        assert_eq!(20, amount(recycling.take_items(20)));
        assert_eq!(2, recycling.wrecks.len());
        assert_eq!(5, amount(recycling.take_items(20)));
        assert_eq!(1, recycling.wrecks.len());
        assert_eq!(5, amount(recycling.take_items(20)));
        assert!(recycling.is_idle());
        assert!(recycling.take_items(20).is_empty());
    }
}
