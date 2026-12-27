use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Component;
use economy::Inventory;
use game_data::ItemId;
use std::collections::{BTreeMap, BTreeSet};

/// Nobody is able to use this [Gate](crate::components::Gate) until somebody opens it, which takes a lot of goods.
///
/// The gate on the other side is closed as well, but has its own goods. As soon as one of them is opened, both of them are,
/// and there's no way to close them again. Nothing is left of whatever has been delivered.
#[derive(Component, Default)]
pub struct ClosedGate {
    /// Everything that has to be delivered before somebody is able to open it.
    pub required_goods: BTreeMap<ItemId, u32>,

    /// All factions whose traders deliver these goods on their own.
    pub suppliers: BTreeSet<PersistentFactionId>,
}

impl ClosedGate {
    /// Whether everything is there, so that somebody only has to open it.
    pub fn is_ready(&self, inventory: &Inventory) -> bool {
        let mut goods = self.required_goods.iter();
        goods.all(|(item, amount)| inventory.available_right_now(item) >= *amount)
    }
}
