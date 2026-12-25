use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// Identifies an entry of a data file, such as an item or a recipe.
///
/// Doesn't contain the name itself, since comparing numbers is a lot faster.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id<T> {
    hash: u64,
    #[serde(skip)]
    phantom: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// The same name always leads to the same id. Save files rely on that, so it has to stay like this.
    #[must_use]
    pub const fn from_name(name: &str) -> Self {
        // FNV-1a, see http://www.isthe.com/chongo/tech/comp/fnv/
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let bytes = name.as_bytes();
        let mut i = 0;
        // Constant functions don't support for loops yet
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            i += 1;
        }

        Self {
            hash,
            phantom: PhantomData,
        }
    }
}

// Deriving any of these would only work if T implements them as well.
impl<T> Debug for Id<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "Id({})", self.hash)
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.hash.cmp(&other.hash)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ItemData;
    use rstest::rstest;

    /// These come from the official list of test vectors: http://www.isthe.com/chongo/src/fnv/test_fnv.c
    #[rstest]
    #[case("", 0xcbf2_9ce4_8422_2325)]
    #[case("a", 0xaf63_dc4c_8601_ec8c)]
    #[case("foobar", 0x8594_4171_f739_67e8)]
    fn names_always_lead_to_the_same_id(#[case] name: &str, #[case] expected: u64) {
        assert_eq!(expected, Id::<ItemData>::from_name(name).hash);
    }
}
