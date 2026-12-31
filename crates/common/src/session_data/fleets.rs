use crate::commands::TaskInsertionMode;
use crate::constants;
use crate::session_data::ShipTemplateId;
use crate::types::local_hex_position::LocalHexPosition;
use crate::types::persistent_entity_id::{
    NextPersistentIds, PersistentEntityId, PersistentFactionId, PersistentShipId,
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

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

    /// Ships retreat once there's less left of their hull. Those without a fleet can't choose.
    #[must_use]
    pub fn retreat_limit_of(&self, fleet: Option<FleetId>) -> u32 {
        let fleet = fleet.and_then(|x| self.get(x));
        fleet
            .map(|x| x.supplies)
            .unwrap_or_default()
            .retreat_limit()
    }
}

/// Lots of ships that receive orders as a whole.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Fleet {
    pub owner: PersistentFactionId,
    pub name: String,
    /// The first one is what the fleet is doing right now. Only the last one may go on forever.
    /// Without any order, everyone waits and attacks all enemies which are in the same sector.
    orders: VecDeque<QueuedFleetOrder>,
    next_order_id: u32,
    /// Whether its ships still have to find out about the current order.
    is_order_new: bool,
    /// All orders have to wait until everyone is back from the closest shipyard.
    is_resupplying: bool,
    pub supplies: FleetSupplies,
    /// How many ships of every template it should consist of. Whoever is part of it without being in here is a spare ship,
    /// unless there's nothing in here at all.
    wanted_ships: BTreeMap<ShipTemplateId, u32>,
}

impl Fleet {
    fn new(owner: PersistentFactionId, name: String) -> Self {
        Self {
            owner,
            name,
            orders: VecDeque::new(),
            next_order_id: 0,
            is_order_new: false,
            is_resupplying: false,
            supplies: FleetSupplies::default(),
            wanted_ships: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn wanted_ships(&self) -> &BTreeMap<ShipTemplateId, u32> {
        &self.wanted_ships
    }

    /// Wanting none of them is the same as not mentioning them.
    pub fn set_wanted_ships(&mut self, ships: impl IntoIterator<Item = (ShipTemplateId, u32)>) {
        self.wanted_ships = ships.into_iter().filter(|(_, x)| *x > 0).collect();
    }

    /// How many of these ships the fleet doesn't need. As long as nobody has decided what it should consist of, that's none.
    #[must_use]
    pub fn count_spare(&self, template: ShipTemplateId, ships: u32) -> u32 {
        if self.wanted_ships.is_empty() {
            return 0;
        }
        let wanted = self.wanted_ships.get(&template).copied();
        ships.saturating_sub(wanted.unwrap_or(0))
    }

    #[must_use]
    pub fn order(&self) -> Option<&FleetOrder> {
        self.orders.front().map(|x| &x.order)
    }

    /// All of them, starting with the current one.
    #[must_use]
    pub fn orders(&self) -> &VecDeque<QueuedFleetOrder> {
        &self.orders
    }

    /// Whatever goes on forever is over as soon as something else comes after it.
    /// If this replaces the current order, the ships drop everything else for it.
    pub fn add_order(&mut self, order: FleetOrder, insertion_mode: TaskInsertionMode) {
        let previous = self.orders.front().map(|x| x.id);
        let is_endless = order.is_endless();
        let queued = QueuedFleetOrder {
            id: self.next_order_id,
            order,
        };
        self.next_order_id += 1;
        match insertion_mode {
            TaskInsertionMode::Append => {
                if self.orders.back().is_some_and(|x| x.order.is_endless()) {
                    self.orders.pop_back();
                }
                self.orders.push_back(queued);
            }
            TaskInsertionMode::Prepend => {
                if is_endless {
                    self.orders.clear();
                }
                self.orders.push_front(queued);
                self.is_resupplying = false;
            }
        }
        self.is_order_new |= previous != self.orders.front().map(|x| x.id);
    }

    /// If that's the current one, the ships drop it and continue with the next one.
    /// Doesn't do anything if that's already done.
    pub fn cancel_order(&mut self, id: u32) {
        let is_current = self.orders.front().is_some_and(|x| x.id == id);
        self.orders.retain(|x| x.id != id);
        self.is_order_new |= is_current;
    }

    /// Forgets all orders, and everyone stays where they are.
    pub fn stop(&mut self) {
        self.orders.clear();
        self.is_order_new = true;
        self.is_resupplying = false;
    }

    /// The current order is done, so the next one follows. Whatever the ships are doing right now is fine.
    pub fn finish_order(&mut self) {
        let finished = self.orders.pop_front();
        if let Some(FleetOrder::Clear(position)) = finished.map(|x| x.order)
            && self.orders.is_empty()
        {
            self.add_order(FleetOrder::Defend(position), TaskInsertionMode::Append);
            self.is_order_new = false;
        }
    }

    #[must_use]
    pub fn is_resupplying(&self) -> bool {
        self.is_resupplying
    }

    /// Whoever isn't as good as new leaves, and all others wait for them.
    pub fn start_resupply(&mut self) {
        self.is_resupplying = true;
        self.is_order_new = true;
    }

    /// Everyone is back, so the fleet continues with its orders.
    pub fn finish_resupply(&mut self) {
        self.is_resupplying = false;
    }

    /// Returns whether there's a new order, but only once for each of them.
    pub fn take_new_order(&mut self) -> bool {
        std::mem::take(&mut self.is_order_new)
    }
}

/// An order, together with something that tells it apart from all the others of the same fleet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct QueuedFleetOrder {
    pub id: u32,
    pub order: FleetOrder,
}

/// What a fleet is supposed to do.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum FleetOrder {
    /// Fly there without attacking anyone on the way. Ends as soon as everybody has arrived.
    Move(LocalHexPosition),
    /// Go after a ship, a station or a colony, no matter where it is, until there's nothing left of it.
    Attack(PersistentEntityId),
    /// Destroy everything hostile inside of this sector. After that, it's defended, unless there's another order.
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
            Self::Attack(_) | Self::Escort(_) => None,
        }
    }

    /// Whether the fleet would do this forever.
    #[must_use]
    pub fn is_endless(&self) -> bool {
        match self {
            Self::Defend(_) | Self::Escort(_) => true,
            Self::Move(_) | Self::Attack(_) | Self::Clear(_) => false,
        }
    }
}

/// The reasons for which ships may leave their fleet for a while, and whether others may join it.
/// Turning them off is meant for fleets behind enemy lines, where nobody would survive the way back.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub struct FleetSupplies {
    /// Whether ships get more ammunition before they have to do without.
    pub is_reloading: bool,
    /// Whether badly damaged ships get repairs.
    pub is_retreating: bool,
    /// They do so once there's less left of their hull, in percent. Has to be [valid](Self::is_valid).
    pub retreat_below: u32,
    /// Whether missing ships are replaced. If not, those which are still on their way end up in the reserve.
    pub is_requesting_ships: bool,
}

impl Default for FleetSupplies {
    fn default() -> Self {
        Self {
            is_reloading: true,
            is_retreating: true,
            retreat_below: constants::RETREAT_BELOW_HULL_PERCENTAGE,
            is_requesting_ships: true,
        }
    }
}

impl FleetSupplies {
    /// Nobody retreats with more than that. Zero if they never do.
    #[must_use]
    pub fn retreat_limit(&self) -> u32 {
        match self.is_retreating {
            true => self.retreat_below,
            false => 0,
        }
    }

    /// Players aren't able to choose any other limits.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        constants::RETREAT_LIMITS.contains(&self.retreat_below)
            && self
                .retreat_below
                .is_multiple_of(constants::RETREAT_LIMIT_STEP)
    }

    #[must_use]
    pub fn with_higher_limit(self) -> Self {
        self.with_limit(
            self.retreat_below
                .saturating_add(constants::RETREAT_LIMIT_STEP),
        )
    }

    #[must_use]
    pub fn with_lower_limit(self) -> Self {
        self.with_limit(
            self.retreat_below
                .saturating_sub(constants::RETREAT_LIMIT_STEP),
        )
    }

    fn with_limit(mut self, limit: u32) -> Self {
        let limits = constants::RETREAT_LIMITS;
        self.retreat_below = limit.clamp(*limits.start(), *limits.end());
        self
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::persistent_entity_id::PersistentStationId;
    use TaskInsertionMode::{Append, Prepend};
    use bevy::prelude::Vec2;
    use hexx::Hex;
    use rstest::rstest;

    fn at(x: f32) -> LocalHexPosition {
        LocalHexPosition::new(Hex::ZERO, Vec2::new(x, 0.0))
    }

    fn create_fleet(orders: impl IntoIterator<Item = FleetOrder>) -> Fleet {
        let mut fleet = Fleet::new(PersistentFactionId::next(), "Fleet".to_string());
        for order in orders {
            fleet.add_order(order, Append);
        }
        fleet.take_new_order();
        fleet
    }

    fn orders(fleet: &Fleet) -> Vec<FleetOrder> {
        fleet.orders().iter().map(|x| x.order.clone()).collect()
    }

    #[rstest]
    #[case::append([FleetOrder::Move(at(1.0))], Append, FleetOrder::Clear(at(2.0)), &[0, 9], false)]
    #[case::prepend([FleetOrder::Move(at(1.0))], Prepend, FleetOrder::Clear(at(2.0)), &[9, 0], true)]
    #[case::first([], Append, FleetOrder::Clear(at(2.0)), &[9], true)]
    #[case::after_endless([FleetOrder::Defend(at(1.0))], Append, FleetOrder::Clear(at(2.0)), &[9], true)]
    #[case::interrupts_endless([FleetOrder::Defend(at(1.0))], Prepend, FleetOrder::Clear(at(2.0)), &[9, 0], true)]
    #[case::append_endless([FleetOrder::Move(at(1.0))], Append, FleetOrder::Defend(at(2.0)), &[0, 9], false)]
    #[case::prepend_endless([FleetOrder::Move(at(1.0))], Prepend, FleetOrder::Defend(at(2.0)), &[9], true)]
    fn only_the_last_order_goes_on_forever(
        #[case] existing: impl IntoIterator<Item = FleetOrder>,
        #[case] insertion_mode: TaskInsertionMode,
        #[case] order: FleetOrder,
        // The index of an existing order, or 9 for the new one
        #[case] expected: &[usize],
        #[case] is_new: bool,
    ) {
        let mut fleet = create_fleet(existing);
        let existing = orders(&fleet);
        fleet.add_order(order.clone(), insertion_mode);
        let expected = expected.iter().map(|x| existing.get(*x).unwrap_or(&order));
        let expected: Vec<_> = expected.cloned().collect();
        assert_eq!(expected, orders(&fleet));
        assert_eq!(is_new, fleet.take_new_order());
    }

    #[test]
    fn sectors_are_only_defended_if_nothing_else_comes_next() {
        let attack = FleetOrder::Attack(PersistentStationId::next().into());
        let mut fleet = create_fleet([
            FleetOrder::Clear(at(1.0)),
            attack.clone(),
            FleetOrder::Clear(at(2.0)),
        ]);
        fleet.finish_order();
        assert_eq!(Some(&attack), fleet.order());
        fleet.finish_order();
        fleet.finish_order();
        assert_eq!(vec![FleetOrder::Defend(at(2.0))], orders(&fleet));
        assert!(!fleet.take_new_order());
        fleet.finish_order();
        assert_eq!(None, fleet.order());
    }

    #[test]
    fn orders_can_be_cancelled_one_by_one() {
        let mut fleet = create_fleet([1.0, 2.0, 3.0].map(|x| FleetOrder::Move(at(x))));
        let ids: Vec<_> = fleet.orders().iter().map(|x| x.id).collect();
        fleet.cancel_order(ids[1]);
        assert!(!fleet.take_new_order());
        assert_eq!(2, fleet.orders().len());
        // It's already gone
        fleet.cancel_order(ids[1]);
        assert_eq!(2, fleet.orders().len());
        fleet.cancel_order(ids[0]);
        assert!(fleet.take_new_order());
        assert_eq!(vec![FleetOrder::Move(at(3.0))], orders(&fleet));
    }

    #[test]
    fn urgent_orders_do_not_wait_for_repairs() {
        let mut fleet = create_fleet([]);
        fleet.start_resupply();
        fleet.add_order(FleetOrder::Move(at(1.0)), Append);
        assert!(fleet.is_resupplying());
        fleet.add_order(FleetOrder::Move(at(2.0)), Prepend);
        assert!(!fleet.is_resupplying());
        fleet.start_resupply();
        fleet.stop();
        assert!(!fleet.is_resupplying());
        assert_eq!(None, fleet.order());
    }

    #[test]
    fn limits_stay_within_their_range() {
        let mut supplies = FleetSupplies::default();
        assert_eq!(30, supplies.retreat_limit());
        assert_eq!(40, supplies.with_higher_limit().retreat_limit());
        for _ in 0..20 {
            supplies = supplies.with_higher_limit();
            assert!(supplies.is_valid());
        }
        assert_eq!(90, supplies.retreat_limit());
        for _ in 0..20 {
            supplies = supplies.with_lower_limit();
            assert!(supplies.is_valid());
        }
        assert_eq!(10, supplies.retreat_limit());
        supplies.is_retreating = false;
        assert_eq!(0, supplies.retreat_limit());
        for retreat_below in [0, 35, 100] {
            supplies.retreat_below = retreat_below;
            assert!(!supplies.is_valid());
        }
    }
}
