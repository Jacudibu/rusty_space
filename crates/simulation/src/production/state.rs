use crate::production::production_kind::ProductionKind;
use crate::production::production_started_event::ProductionStartedEvent;
use bevy::prelude::{Entity, Query, ResMut, Resource};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTimestamp};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::collections::binary_heap::PeekMut;

/// Keeps track of all ongoing production runs within in the ECS.
///
/// By using a binary heap to store references and timers to all ongoing production,
/// testing for finished production runs is O(1), and starting a new run is O(1)~ + O(log n).
#[derive(Resource)]
pub struct GlobalProductionState {
    elements: BinaryHeap<SingleProductionState>,
}

impl Default for GlobalProductionState {
    fn default() -> Self {
        Self {
            elements: BinaryHeap::with_capacity(200),
        }
    }
}

impl GlobalProductionState {
    pub fn insert(&mut self, value: SingleProductionState) {
        self.elements.push(value);
    }

    /// Forgets a production run that was cancelled.
    /// If there's more than one that looks exactly the same, the others are still going to be finished.
    pub fn remove(&mut self, value: &SingleProductionState) {
        let mut is_removed = false;
        self.elements
            .retain(|x| x != value || std::mem::replace(&mut is_removed, true));
    }

    /// Has to be called for everyone who isn't there anymore.
    pub fn remove_all_of(&mut self, entity: Entity) {
        self.elements.retain(|x| x.entity != entity);
    }

    /// Removes the next production run that's already finished. The order of runs which finished at the same time is random.
    pub fn pop_finished(
        &mut self,
        now: CurrentSimulationTimestamp,
    ) -> Option<SingleProductionState> {
        let next = self.elements.peek_mut()?;
        now.has_passed(next.finished_at).then(|| PeekMut::pop(next))
    }
}

/// None of this is part of the save data, as every producer already knows what it's working on.
pub fn rebuild_production_state(
    mut state: ResMut<GlobalProductionState>,
    facilities: Query<(Entity, &ProductionFacility)>,
    shipyards: Query<(Entity, &Shipyard)>,
) {
    let items = facilities.iter().flat_map(|(entity, facility)| {
        facility.modules.iter().flat_map(move |(id, module)| {
            module
                .running_recipes
                .iter()
                .map(move |x| (entity, ProductionKind::Item(*id), x.finished_at))
        })
    });
    let ships = shipyards.iter().flat_map(|(entity, shipyard)| {
        shipyard.modules.iter().flat_map(move |(id, module)| {
            module
                .active
                .iter()
                .map(move |x| (entity, ProductionKind::Shipyard(*id), x.finished_at))
        })
    });

    state.elements = items
        .chain(ships)
        .map(|(entity, kind, finished_at)| SingleProductionState {
            entity,
            kind,
            finished_at,
        })
        .collect();
}

#[derive(Eq, PartialEq)]
pub struct SingleProductionState {
    pub entity: Entity,
    pub kind: ProductionKind,
    pub finished_at: SimulationTimestamp,
}

impl From<&ProductionStartedEvent> for SingleProductionState {
    fn from(value: &ProductionStartedEvent) -> Self {
        SingleProductionState {
            entity: value.entity,
            kind: value.kind,
            finished_at: value.finishes_at,
        }
    }
}

impl Ord for SingleProductionState {
    fn cmp(&self, other: &Self) -> Ordering {
        // Inverted ordering so heap.max is our min element
        other.finished_at.cmp(&self.finished_at)
    }
}

impl PartialOrd for SingleProductionState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod test {
    #[test]
    fn forgets_everything_about_destroyed_stations() {
        let mut state = GlobalProductionState::default();
        let other = Entity::from_raw_u32(1_234).unwrap();
        for i in 0..10 {
            state.insert(run(i));
            state.insert(SingleProductionState {
                entity: other,
                ..run(i)
            });
        }
        state.remove_all_of(run(0).entity);
        assert_eq!(10, state.elements.len());
        assert!(state.elements.iter().all(|x| x.entity == other));
    }

    use super::*;
    use game_data::SHIPYARD_MODULE_T0_ID;
    use rstest::rstest;

    fn run(finished_at: u64) -> SingleProductionState {
        SingleProductionState {
            entity: Entity::PLACEHOLDER,
            kind: ProductionKind::Shipyard(SHIPYARD_MODULE_T0_ID),
            finished_at: SimulationTimestamp::from(finished_at),
        }
    }

    #[rstest]
    #[case::only_one_of_them(2, vec![1, 2, 3])]
    #[case::first(1, vec![2, 2, 3])]
    #[case::already_gone(5, vec![1, 2, 2, 3])]
    fn remove(#[case] removed: u64, #[case] expected: Vec<u64>) {
        let mut state = GlobalProductionState::default();
        for finished_at in [2, 1, 3, 2] {
            state.insert(run(finished_at));
        }
        state.remove(&run(removed));

        let mut remaining = state.elements.into_vec();
        remaining.sort_by_key(|x| x.finished_at);
        let remaining: Vec<_> = remaining.into_iter().map(|x| x.finished_at).collect();
        let expected: Vec<_> = expected
            .into_iter()
            .map(SimulationTimestamp::from)
            .collect();
        assert_eq!(expected, remaining);
    }
}
