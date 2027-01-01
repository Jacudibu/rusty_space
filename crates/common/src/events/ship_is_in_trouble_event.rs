use crate::types::entity_wrappers::ShipEntity;
use bevy::prelude::Message;

/// Something has happened that might be a reason to retreat.
///
/// It's only sent once when it happens. That way, whoever gets another order afterwards doesn't retreat again right away.
#[derive(Message, Clone, Debug)]
pub struct ShipIsInTroubleEvent {
    pub ship: ShipEntity,
    pub trouble: Trouble,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Somebody has started to fire at the ship. If they never stop, this doesn't happen again.
    UnderAttack,
    /// There's not much left of its hull.
    BadlyDamaged,
    /// None of the guns that need ammunition are able to fire anymore.
    OutOfAmmunition,
}
