/// What is our own role in an upcoming trade?
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TradeIntent {
    Buy,
    Sell,
}

impl TradeIntent {
    /// The role of our trading partner.
    pub fn inverted(self) -> Self {
        match self {
            TradeIntent::Buy => TradeIntent::Sell,
            TradeIntent::Sell => TradeIntent::Buy,
        }
    }
}
