use game_data::{Id, Manifest};
use rand::RngExt;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;

/// The chance to find a second resource on the same planet.
const SECOND_RESOURCE_CHANCE: f64 = 0.25;
/// How common it is to have that many kinds of asteroids next to each other, in percent.
const KINDS_OF_ASTEROIDS: [(u32, RangeInclusive<u32>); 3] = [(60, 2..=2), (30, 3..=3), (10, 4..=4)];
/// How many asteroids there are of each kind, compared to the other ones next to them.
const RATIO_OF_ASTEROIDS: RangeInclusive<u32> = 20..=100;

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

/// Most planets only have a single resource, so there's always a reason to look for other ones.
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
    others: Vec<T>,
    weight: impl Fn(&T) -> u64,
) -> Vec<T> {
    let amount = if rng.random_bool(SECOND_RESOURCE_CHANCE) {
        2
    } else {
        1
    };
    add_until(rng, amount, guaranteed, others, weight)
}

/// There are always at least two kinds of asteroids, unless there's nothing else to choose from.
pub(crate) fn choose_kinds_of_asteroids<T: Copy>(
    rng: &mut ChaCha8Rng,
    guaranteed: Vec<T>,
    others: Vec<T>,
    weight: impl Fn(&T) -> u64,
) -> Vec<T> {
    let amount = choose_from_ranges(rng, &KINDS_OF_ASTEROIDS) as usize;
    add_until(rng, amount, guaranteed, others, weight)
}

fn add_until<T: Copy>(
    rng: &mut ChaCha8Rng,
    amount: usize,
    mut result: Vec<T>,
    mut others: Vec<T>,
    weight: impl Fn(&T) -> u64,
) -> Vec<T> {
    for _ in result.len()..amount {
        let weights: Vec<_> = others.iter().map(&weight).collect();
        if let Some(index) = choose_index(rng, &weights) {
            result.push(others.remove(index));
        }
    }
    result
}

/// Everything gets a random share of the total. The first one always has the largest one.
pub(crate) fn share_between<T: Copy>(
    rng: &mut ChaCha8Rng,
    kinds: &[T],
    total: u32,
) -> Vec<(T, u32)> {
    let ratios = kinds.iter().map(|_| rng.random_range(RATIO_OF_ASTEROIDS));
    let mut ratios: Vec<_> = ratios.collect();
    ratios.sort_unstable_by(|a, b| b.cmp(a));
    let sum: u32 = ratios.iter().sum();

    let amounts = ratios.iter().map(|x| total * x / sum.max(1));
    let mut result: Vec<_> = kinds.iter().copied().zip(amounts).collect();
    let remaining = total - result.iter().map(|(_, amount)| amount).sum::<u32>();
    if let Some((_, amount)) = result.first_mut() {
        *amount += remaining;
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

    #[test]
    fn asteroids_are_never_alone() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut amounts = [0; 5];
        for _ in 0..1000 {
            let kinds =
                choose_kinds_of_asteroids(&mut rng, vec!['a'], vec!['b', 'c', 'd', 'e'], |_| 1);
            assert_eq!('a', kinds[0]);
            amounts[kinds.len()] += 1;
        }
        assert_eq!([0, 0], amounts[..2]);
        assert!(amounts[2] > amounts[3] && amounts[3] > amounts[4] && amounts[4] > 50);

        // There's no other way if everything else is turned off
        let kinds =
            choose_kinds_of_asteroids(&mut rng, vec![], vec!['a', 'b'], |x| u64::from(*x == 'a'));
        assert_eq!(vec!['a'], kinds);
    }

    #[test]
    fn everything_belongs_to_somebody() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut shares = Vec::new();
        for total in 100..400 {
            let amounts = share_between(&mut rng, &['a', 'b'], total);
            let [(_, first), (_, second)] = amounts[..] else {
                panic!("Something is missing");
            };
            assert_eq!(total, first + second);
            assert!(first >= second && second > 0);
            shares.push(second * 100 / total);
        }
        assert!(shares.iter().min().unwrap() < &20);
        assert!(shares.iter().max().unwrap() > &45);
        assert!(share_between(&mut rng, &[] as &[char], 100).is_empty());
    }
}
