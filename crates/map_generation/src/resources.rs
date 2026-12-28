use game_data::{Id, Manifest};
use rand::RngExt;
use rand::prelude::IndexedRandom;
use rand::rngs::ChaCha8Rng;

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

/// Most places only have a single resource, so there's always a reason to look for other ones.
///
/// Empty if there's nothing to choose from.
pub(crate) fn choose_resources<T: Copy>(rng: &mut ChaCha8Rng, all: &[T]) -> Vec<T> {
    let amount = if rng.random_bool(SECOND_RESOURCE_CHANCE) {
        2
    } else {
        1
    };
    all.sample(rng, amount).copied().collect()
}
