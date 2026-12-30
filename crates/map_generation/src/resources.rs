use game_data::{Id, Manifest};
use rand::RngExt;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;

/// The chance to find a second resource next to the first one.
const SECOND_RESOURCE_CHANCE: f64 = 0.25;

/// Everything that fits, always in the same order.
pub(crate) fn sorted_ids<T>(manifest: &Manifest<T>, filter: impl Fn(&T) -> bool) -> Vec<Id<T>> {
    let mut result: Vec<_> = manifest
        .iter()
        .filter(|(_, x)| filter(x))
        .map(|(id, _)| *id)
        .collect();
    result.sort_unstable();
    result
}

/// Something with twice the weight of something else is chosen twice as often.
/// Returns its index, or None if none of them has any weight.
pub(crate) fn choose_index(rng: &mut ChaCha8Rng, weights: &[u64]) -> Option<usize> {
    let total: u64 = weights.iter().sum();
    if total == 0 {
        return None;
    }
    let mut number = rng.random_range(0..total);
    weights.iter().position(|weight| {
        let is_chosen = number < *weight;
        number = number.saturating_sub(*weight);
        is_chosen
    })
}

/// Chooses one of these ranges by its [weight](choose_index), and then a number inside of it.
pub(crate) fn choose_from_ranges<const N: usize>(
    rng: &mut ChaCha8Rng,
    ranges: &[(u32, RangeInclusive<u32>); N],
) -> u32 {
    let weights = ranges.each_ref().map(|(weight, _)| u64::from(*weight));
    let index = choose_index(rng, &weights).expect("There should be something to choose from");
    rng.random_range(ranges[index].1.clone())
}

/// Most places only have a single resource, so there's always a reason to look for other ones.
/// The first one is what there's most of.
///
/// Empty if there's nothing to choose from.
pub(crate) fn choose_resources<T: Copy>(
    rng: &mut ChaCha8Rng,
    all: Vec<T>,
    weight: impl Fn(&T) -> u64,
) -> Vec<T> {
    add_resources(rng, Vec::new(), all, weight)
}

/// Same as [choose_resources], but some of them are always there.
pub(crate) fn add_resources<T: Copy>(
    rng: &mut ChaCha8Rng,
    guaranteed: Vec<T>,
    mut others: Vec<T>,
    weight: impl Fn(&T) -> u64,
) -> Vec<T> {
    let amount = if rng.random_bool(SECOND_RESOURCE_CHANCE) {
        2
    } else {
        1
    };
    let mut result = guaranteed;
    for _ in result.len()..amount {
        let weights: Vec<_> = others.iter().map(&weight).collect();
        if let Some(index) = choose_index(rng, &weights) {
            result.push(others.remove(index));
        }
    }
    result
}

#[cfg(test)]
mod test {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn heavier_things_are_chosen_more_often() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut chosen = [0; 4];
        for _ in 0..1000 {
            chosen[choose_index(&mut rng, &[10, 0, 30, 60]).unwrap()] += 1;
        }
        assert!((70..130).contains(&chosen[0]), "{chosen:?}");
        assert_eq!(0, chosen[1]);
        assert!((250..350).contains(&chosen[2]), "{chosen:?}");
        assert!((550..650).contains(&chosen[3]), "{chosen:?}");

        assert_eq!(None, choose_index(&mut rng, &[0, 0]));
        assert_eq!(None, choose_index(&mut rng, &[]));
    }

    #[test]
    fn resources_are_never_chosen_twice() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut amounts = [0; 3];
        for _ in 0..1000 {
            let resources = choose_resources(&mut rng, vec!['a', 'b'], |_| 1);
            assert!(resources.len() < 2 || resources[0] != resources[1]);
            amounts[resources.len()] += 1;
        }
        assert_eq!(0, amounts[0]);
        assert!((200..300).contains(&amounts[2]), "{amounts:?}");
    }
}
