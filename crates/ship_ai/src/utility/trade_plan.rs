use common::constants;
use common::types::entity_wrappers::TypedEntity;
use game_data::ItemId;

/// The time it takes to get going, slow down, dock and trade with someone.
/// In units of distance a ship could have travelled in the meantime, just like the costs to pass through a gate.
// TODO: Same as for gates, this should depend on the ship.
pub(crate) const STOP_COST: u32 = (constants::SECTOR_SIZE * 2.0) as u32;

/// Describes a complete trade run - first we buy cheap, then we sell high!
pub struct TradePlan {
    /// The [ItemId] of the item that's being traded.
    pub item_id: ItemId,
    /// The amount we are trading.
    pub amount: u32,
    /// The expected profit from this trade plan.
    pub income: Income,
    /// The entity that's going to sell us their good.
    pub seller: TypedEntity,
    /// The entity that's going to buy our goods.
    pub buyer: TypedEntity,
}

/// Describes how to get rid of something that's already inside of our inventory.
pub struct SalePlan {
    /// The [ItemId] of the item that's being sold.
    pub item_id: ItemId,
    /// The amount we are selling.
    pub amount: u32,
    /// The money we'll receive.
    pub income: Income,
    /// The entity that's going to buy our goods.
    pub buyer: TypedEntity,
}

/// How much money (or anything else) there is to be made, in relation to the time that's necessary to do so.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Income {
    pub profit: u64,
    /// In units of distance.
    duration: u64,
}

impl Income {
    /// Doing nothing. Everything with any profit at all is better than this.
    pub const NONE: Self = Self {
        profit: 0,
        duration: 1,
    };

    pub fn new(profit: u64, distance: u32, stops: u32) -> Self {
        Self {
            profit,
            duration: distance as u64 + stops as u64 * STOP_COST as u64,
        }
    }

    pub fn is_better_than(&self, other: &Self) -> bool {
        // Same as profit / duration > other.profit / other.duration, but without any rounding
        self.profit * other.duration > other.profit * self.duration
    }
}
