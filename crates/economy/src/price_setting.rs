use game_data::PriceRange;
use serde::{Deserialize, Serialize};

/// Defines how the price for goods is being calculated.
#[derive(Copy, Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum PriceSetting {
    /// The price is updated dynamically depending on storage capacity, using the provided [PriceRange].
    Dynamic(PriceRange),
    /// The price is fixed to the given value.
    Fixed(u32),
    /// For goods that are only needed once, but nothing happens before all of them are there.
    /// The price starts with the given value. The last goods are worth more than that, otherwise traders would always
    /// find something better to do than flying around with a nearly empty ship.
    UntilComplete(u32),
}

/// As soon as there's less than that missing, whatever remains is always worth the same.
const LAST_GOODS: u32 = 100;

impl PriceSetting {
    pub fn calculate_price(&self, currently_in_storage: u32, item_capacity: u32) -> u32 {
        match self {
            // There's no space for anything, so consider the storage to be full.
            PriceSetting::Dynamic(range) if item_capacity == 0 => range.min,
            PriceSetting::Dynamic(range) => {
                range.calculate(currently_in_storage as f32 / item_capacity as f32)
            }
            PriceSetting::Fixed(value) => *value,
            PriceSetting::UntilComplete(value) => {
                let missing = item_capacity.saturating_sub(currently_in_storage).max(1);
                value.saturating_mul((LAST_GOODS / missing).max(1))
            }
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::nothing_is_there(0, 7)]
    #[case::lots_are_missing(400, 7)]
    #[case::half_a_load_is_missing(450, 14)]
    #[case::ten_are_missing(490, 70)]
    #[case::one_is_missing(499, 700)]
    #[case::complete(500, 700)]
    #[case::too_many(501, 700)]
    fn last_goods_are_worth_more(#[case] in_storage: u32, #[case] expected: u32) {
        let price = PriceSetting::UntilComplete(7);
        assert_eq!(expected, price.calculate_price(in_storage, 500));
    }
}
