use crate::TradeIntent;
use game_data::ItemId;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExchangeWareData {
    Buy(ItemId, u32),
    Sell(ItemId, u32),
}

impl ExchangeWareData {
    pub fn new(intent: TradeIntent, item_id: ItemId, amount: u32) -> Self {
        match intent {
            TradeIntent::Buy => Self::Buy(item_id, amount),
            TradeIntent::Sell => Self::Sell(item_id, amount),
        }
    }

    /// The role of the entity which initiated this exchange.
    pub fn intent(&self) -> TradeIntent {
        match self {
            Self::Buy(..) => TradeIntent::Buy,
            Self::Sell(..) => TradeIntent::Sell,
        }
    }

    pub fn item_id(&self) -> ItemId {
        match self {
            Self::Buy(item_id, _) | Self::Sell(item_id, _) => *item_id,
        }
    }

    pub fn amount(&self) -> u32 {
        match self {
            Self::Buy(_, amount) | Self::Sell(_, amount) => *amount,
        }
    }
}
