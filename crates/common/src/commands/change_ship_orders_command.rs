use crate::session_data::ShipConfigId;
use crate::types::entity_wrappers::StationEntity;
use crate::types::persistent_entity_id::NextPersistentIds;
use crate::types::ship_order::{ShipOrder, ShipOrderId};
use bevy::prelude::Message;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

/// Changes which ships are going to be built at a shipyard. Those which are already under construction aren't affected.
#[derive(Message)]
pub struct ChangeShipOrdersCommand {
    /// The station with the shipyard.
    pub station: StationEntity,
    pub change: ShipOrderChange,
}

/// A single modification of the queue of a shipyard.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShipOrderChange {
    /// Adds another order to the end.
    Add {
        ship_config: ShipConfigId,
        amount: NonZeroU32,
    },
    /// Removes an order, no matter how many of its ships are left.
    Remove(ShipOrderId),
    /// Swaps an order with the one in front of it.
    MoveForward(ShipOrderId),
}

impl ShipOrderChange {
    /// Nothing happens if there's nothing left of the order, or if somebody has already removed it.
    ///
    /// # Returns
    /// Whether the queue has actually been changed.
    pub fn apply(&self, queue: &mut Vec<ShipOrder>, next_ids: &mut NextPersistentIds) -> bool {
        let find = |id| queue.iter().position(|x| x.id == id);

        match *self {
            ShipOrderChange::Add {
                ship_config,
                amount,
            } => queue.push(next_ids.ship_order(ship_config, amount)),
            ShipOrderChange::Remove(id) => {
                let Some(index) = find(id) else {
                    return false;
                };
                queue.remove(index);
            }
            ShipOrderChange::MoveForward(id) => {
                let Some(index) = find(id).filter(|x| *x > 0) else {
                    return false;
                };
                queue.swap(index, index - 1);
            }
        }
        true
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::session_data::ship_configs::{
        MOCK_MINING_SHIP_CONFIG_ID as MINER, MOCK_TRANSPORT_SHIP_CONFIG_ID as TRANSPORTER,
    };
    use rstest::rstest;

    const FINISHED: ShipOrderId = ShipOrderId(0);
    const FIRST: ShipOrderId = ShipOrderId(1);
    const SECOND: ShipOrderId = ShipOrderId(2);
    const THIRD: ShipOrderId = ShipOrderId(3);
    const NEW: ShipOrderId = ShipOrderId(4);

    const ADD: ShipOrderChange = ShipOrderChange::Add {
        ship_config: MINER,
        amount: NonZeroU32::MIN,
    };

    /// All of these orders look the same, apart from their ids.
    #[rstest]
    #[case::add(ADD, Some(vec![FIRST, SECOND, THIRD, NEW]))]
    #[case::remove(ShipOrderChange::Remove(SECOND), Some(vec![FIRST, THIRD]))]
    #[case::remove_first(ShipOrderChange::Remove(FIRST), Some(vec![SECOND, THIRD]))]
    #[case::remove_finished(ShipOrderChange::Remove(FINISHED), None)]
    #[case::move_forward(ShipOrderChange::MoveForward(THIRD), Some(vec![FIRST, THIRD, SECOND]))]
    #[case::move_first(ShipOrderChange::MoveForward(FIRST), None)]
    #[case::move_finished(ShipOrderChange::MoveForward(FINISHED), None)]
    fn apply(#[case] change: ShipOrderChange, #[case] expected: Option<Vec<ShipOrderId>>) {
        let mut next_ids = NextPersistentIds::default();
        let mut queue: Vec<_> = (0..4)
            .map(|_| next_ids.ship_order(TRANSPORTER, NonZeroU32::MIN))
            .collect();
        queue.remove(0);

        assert_eq!(expected.is_some(), change.apply(&mut queue, &mut next_ids));
        let ids: Vec<_> = queue.iter().map(|x| x.id).collect();
        assert_eq!(expected.unwrap_or(vec![FIRST, SECOND, THIRD]), ids);
    }

    #[test]
    fn new_orders_contain_what_was_asked_for() {
        let mut queue = Vec::new();
        let amount = NonZeroU32::new(20).unwrap();
        let change = ShipOrderChange::Add {
            ship_config: MINER,
            amount,
        };
        change.apply(&mut queue, &mut NextPersistentIds::default());
        assert_eq!(
            vec![ShipOrder {
                id: ShipOrderId(0),
                ship_config: MINER,
                amount,
            }],
            queue
        );
    }
}
