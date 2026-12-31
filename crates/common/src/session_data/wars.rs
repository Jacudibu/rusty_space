use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Who fights whom. Everybody else leaves each other alone.
#[derive(Resource, Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Wars {
    /// The lower id always comes first.
    opponents: BTreeSet<(PersistentFactionId, PersistentFactionId)>,
}

impl Wars {
    /// Both sides are going to attack each other from now on.
    pub fn start(&mut self, a: PersistentFactionId, b: PersistentFactionId) {
        if a != b {
            self.opponents.insert((a.min(b), a.max(b)));
        }
    }

    #[must_use]
    pub fn are_enemies(&self, a: PersistentFactionId, b: PersistentFactionId) -> bool {
        self.opponents.contains(&(a.min(b), a.max(b)))
    }

    /// Whether there are no wars at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.opponents.is_empty()
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn wars_affect_both_sides() {
        let [a, b, c] = [(); 3].map(|_| PersistentFactionId::next());
        let mut wars = Wars::default();
        assert!(wars.is_empty());

        wars.start(b, a);
        assert!(wars.are_enemies(a, b) && wars.are_enemies(b, a));
        assert!(!wars.are_enemies(a, c));

        wars.start(c, c);
        assert!(!wars.are_enemies(c, c));
    }
}
