use crate::MapGenerator;
use common::types::map_settings::MapSettings;
use game_data::{ItemId, REFINED_METALS_ITEM_ID, WAFER_ITEM_ID};
use hexx::Hex;

/// How far away from the start a closed gate is. The further away, the more exotic are the goods it needs.
///
/// Players count that in clusters: how many of these gates they have to open one after another to get there.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GateDistance {
    /// Inside the sector players start in, and leads to another one of the same cluster.
    FirstSector,
    /// Leads to one of the first clusters, up to [Self::MAX_CLOSE].
    Close,
    /// Up to [Self::MAX_FAR].
    Far,
    /// Everything else, no matter how far away.
    VeryFar,
}

/// Made in the very first stations. It should only take a moment to get that much.
const FIRST_GOODS: &[(ItemId, u32)] = &[(REFINED_METALS_ITEM_ID, 100), (WAFER_ITEM_ID, 20)];
/// What T1 modules are made of.
const T1_GOODS: &[(ItemId, u32)] = &[
    (ItemId::from_name("steel_beam_item"), 100),
    (ItemId::from_name("panel_item"), 50),
    (ItemId::from_name("machine_part_item"), 50),
];
/// What T2 modules are made of.
const T2_GOODS: &[(ItemId, u32)] = &[
    (ItemId::from_name("superalloy_item"), 100),
    (ItemId::from_name("composite_item"), 50),
    (ItemId::from_name("control_unit_item"), 50),
];
/// What T3 modules are going to be made of. Nobody is able to make any of that yet, so these gates stay closed until then.
const T3_GOODS: &[(ItemId, u32)] = &[
    (ItemId::from_name("smart_plating_item"), 100),
    (ItemId::from_name("superconductor_item"), 50),
    (ItemId::from_name("battery_item"), 50),
];

impl GateDistance {
    pub const ALL: [Self; 4] = [Self::FirstSector, Self::Close, Self::Far, Self::VeryFar];
    /// How many clusters away from the first one.
    pub const MAX_CLOSE: u32 = 2;
    pub const MAX_FAR: u32 = 6;

    fn of_cluster(steps_from_start: u32) -> Self {
        if steps_from_start <= Self::MAX_CLOSE {
            Self::Close
        } else if steps_from_start <= Self::MAX_FAR {
            Self::Far
        } else {
            Self::VeryFar
        }
    }

    /// What it takes to open a gate. There's always at least one of each, no matter how cheap they are.
    pub fn goods(&self, settings: &MapSettings) -> Vec<(ItemId, u32)> {
        let goods = match self {
            Self::FirstSector => FIRST_GOODS,
            Self::Close => T1_GOODS,
            Self::Far => T2_GOODS,
            Self::VeryFar => T3_GOODS,
        };
        let goods = goods.iter();
        goods
            .map(|(item, amount)| (*item, settings.gate_cost.of(*amount).max(1)))
            .collect()
    }
}

impl MapGenerator<'_> {
    /// None if the gates between these two sectors are always open. Both sides always agree on that.
    pub fn distance_of_gate(&self, from: Hex, to: Hex) -> Option<GateDistance> {
        if self.cluster_of(from).contains(&to) {
            let home = self.starting_area().home;
            return [from, to]
                .contains(&home)
                .then_some(GateDistance::FirstSector);
        }
        // What counts is where players get to, not where they come from
        let steps = [from, to].map(|x| self.clusters.steps_from_start(x));
        Some(GateDistance::of_cluster(steps[0].max(steps[1])))
    }

    /// None if the gates between these two sectors are always open.
    pub fn goods_to_open(&self, from: Hex, to: Hex) -> Option<Vec<(ItemId, u32)>> {
        let distance = self.distance_of_gate(from, to)?;
        Some(distance.goods(self.settings))
    }
}
