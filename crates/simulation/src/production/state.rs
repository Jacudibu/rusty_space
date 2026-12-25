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
