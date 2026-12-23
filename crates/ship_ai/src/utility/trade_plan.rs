use common::types::entity_wrappers::TypedEntity;
use game_data::ItemId;

/// Describes a complete trade run - first we buy cheap, then we sell high!
pub struct TradePlan {
    /// The [ItemId] of the item that's being traded.
    pub item_id: ItemId,
    /// The amount we are trading.
    pub amount: u32,
    /// The expected profit from this trade plan.
    pub profit: u64,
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
    pub revenue: u64,
    /// The entity that's going to buy our goods.
    pub buyer: TypedEntity,
}
