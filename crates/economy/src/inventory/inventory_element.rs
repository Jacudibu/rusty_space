use bevy::prelude::default;

#[derive(Default)]
pub struct InventoryElement {
    /// The amount that's currently inside this inventory, disregarding any reservations.
    pub current: u32,

    /// Reserved goods for upcoming sales from an already existing sell order.
    pub planned_selling: u32,

    /// Amount of items which are right now getting delivered to this inventory by ships.
    pub planned_incoming: u32,

    /// The maximum amount of this item that should be stored in here, so it doesn't block the space for everything else.
    pub storage_limit: Option<u32>,

    /// Current + Buying + Selling + Producing
    pub total: u32,
}

impl InventoryElement {
    pub fn new(amount: u32) -> Self {
        Self {
            current: amount,
            total: amount,
            ..default()
        }
    }

    /// Adds the given amount of items to this inventory.
    #[inline]
    pub fn add(&mut self, amount: u32) {
        self.current += amount;
        self.total += amount;
    }

    /// Removes the given amount of items from this inventory.
    #[inline]
    pub fn remove(&mut self, amount: u32) {
        self.current -= amount;
        self.total -= amount;
    }

    /// Reserves the specified amount as incoming.
    #[inline]
    pub fn add_incoming(&mut self, amount: u32) {
        self.planned_incoming += amount;
        self.total += amount;
    }

    /// The amount of unreserved goods currently available in this inventory
    #[inline]
    pub fn available_right_now(&self) -> u32 {
        self.current - self.planned_selling
    }

    /// The amount of storage space (in items) that's used by this item, including everything that's on its way.
    #[inline]
    pub fn occupied(&self) -> u32 {
        self.current + self.planned_incoming
    }

    /// How many additional items may be stored before the [storage limit](Self::storage_limit) is reached.
    #[inline]
    pub fn remaining_until_limit(&self) -> u32 {
        self.storage_limit
            .map_or(u32::MAX, |x| x.saturating_sub(self.occupied()))
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn new() {
        let element = InventoryElement::new(10);
        assert_eq!(10, element.current);
        assert_eq!(10, element.total);
        assert_eq!(0, element.planned_incoming);
        assert_eq!(0, element.planned_selling);
        assert_eq!(None, element.storage_limit);
    }

    #[test]
    fn add() {
        let mut element = InventoryElement::new(0);
        element.add(5);
        element.add(3);
        assert_eq!(8, element.current);
        assert_eq!(8, element.total);
        assert_eq!(0, element.planned_incoming);
        assert_eq!(0, element.planned_selling);
        assert_eq!(None, element.storage_limit);
    }

    #[test]
    fn remove() {
        let mut element = InventoryElement::new(10);
        element.remove(5);
        element.remove(3);
        assert_eq!(2, element.current);
        assert_eq!(2, element.total);
        assert_eq!(0, element.planned_incoming);
        assert_eq!(0, element.planned_selling);
        assert_eq!(None, element.storage_limit);
    }
}
