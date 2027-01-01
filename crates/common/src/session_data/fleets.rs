use crate::types::local_hex_position::LocalHexPosition;
use crate::types::persistent_entity_id::{
    NextPersistentIds, PersistentFactionId, PersistentShipId,
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identifies a [Fleet]. Never used twice, not even after it has been disbanded.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FleetId(pub(crate) u64);

/// Every fleet there is.
///
/// Who's part of them is up to the ships, see [ShipRole::Fleet](crate::types::ship_role::ShipRole::Fleet).
#[derive(Resource, Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Fleets(BTreeMap<FleetId, Fleet>);

impl Fleets {
    pub fn create(
        &mut self,
        owner: PersistentFactionId,
        name: String,
        next_ids: &mut NextPersistentIds,
    ) -> FleetId {
        let id = next_ids.fleet();
        self.0.insert(id, Fleet::new(owner, name));
        id
    }

    #[must_use]
    pub fn get(&self, id: FleetId) -> Option<&Fleet> {
        self.0.get(&id)
    }

    pub fn get_mut(&mut self, id: FleetId) -> Option<&mut Fleet> {
        self.0.get_mut(&id)
    }

    /// Its ships are on their own after that.
    pub fn disband(&mut self, id: FleetId) {
        self.0.remove(&id);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The oldest one comes first.
    pub fn iter(&self) -> impl Iterator<Item = (FleetId, &Fleet)> {
        self.0.iter().map(|(id, fleet)| (*id, fleet))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (FleetId, &mut Fleet)> {
        self.0.iter_mut().map(|(id, fleet)| (*id, fleet))
    }

    pub fn of(&self, faction: PersistentFactionId) -> impl Iterator<Item = (FleetId, &Fleet)> {
        self.iter().filter(move |(_, x)| x.owner == faction)
    }
}

/// Lots of ships that receive orders as a whole.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Fleet {
    pub owner: PersistentFactionId,
    pub name: String,
    /// Without any order, everyone waits and attacks all enemies which are in the same sector.
    order: Option<FleetOrder>,
    /// Whether its ships still have to find out about the current order.
    is_order_new: bool,
    pub supplies: FleetSupplies,
}

impl Fleet {
    fn new(owner: PersistentFactionId, name: String) -> Self {
        Self {
            owner,
            name,
            order: None,
            is_order_new: false,
            supplies: FleetSupplies::default(),
        }
    }

    #[must_use]
    pub fn order(&self) -> Option<&FleetOrder> {
        self.order.as_ref()
    }

    /// The ships drop everything else for this.
    pub fn give_order(&mut self, order: Option<FleetOrder>) {
        self.order = order;
        self.is_order_new = true;
    }

    /// What comes after an order that's done. Whatever the ships are doing right now is fine.
    pub fn continue_with(&mut self, order: Option<FleetOrder>) {
        self.order = order;
    }

    /// Returns whether there's a new order, but only once for each of them.
    pub fn take_new_order(&mut self) -> bool {
        std::mem::take(&mut self.is_order_new)
    }
}

/// What a fleet is supposed to do.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum FleetOrder {
    /// Fly there without attacking anyone on the way. Ends as soon as everybody has arrived.
    Move(LocalHexPosition),
    /// Destroy everything hostile inside of this sector. After that, it's defended.
    Clear(LocalHexPosition),
    /// Attack everyone hostile who comes into this sector, and wait at this position until then.
    Defend(LocalHexPosition),
    /// Follow a ship, and attack all enemy ships that are in the same sector.
    Escort(PersistentShipId),
}

impl FleetOrder {
    /// Where the fleet is supposed to be, unless that depends on somebody else.
    #[must_use]
    pub fn position(&self) -> Option<&LocalHexPosition> {
        match self {
            Self::Move(position) | Self::Clear(position) | Self::Defend(position) => Some(position),
            Self::Escort(_) => None,
        }
    }
}

/// The reasons for which ships may leave their fleet for a while.
/// Turning them off is meant for fleets behind enemy lines, where nobody would survive the way back.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct FleetSupplies {
    /// Whether ships get more ammunition before they have to do without.
    pub is_reloading: bool,
    /// Whether badly damaged ships get repairs.
    pub is_retreating: bool,
}

impl Default for FleetSupplies {
    fn default() -> Self {
        Self {
            is_reloading: true,
            is_retreating: true,
        }
    }
}
