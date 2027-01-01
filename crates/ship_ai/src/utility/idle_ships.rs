use crate::utility::task_filters::ShipIsIdleFilter;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, Without};
use common::components::ship_behavior::ShipBehavior;
use common::components::{Retreat, Ship};
use common::constants;
use common::simulation_time::SimulationTime;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::ShipBehaviorData;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct IdleShip<T: ShipBehaviorData + 'static> {
    pub entity: Entity,
    pub behavior: &'static mut ShipBehavior<T>,
    pub position: &'static SectorPosition,
    ship: &'static Ship,
}

/// All ships with the provided behavior which currently have nothing to do. Those who retreat take care of that first.
#[derive(SystemParam)]
pub(crate) struct IdleShips<'w, 's, T: ShipBehaviorData + 'static> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<'w, 's, IdleShip<T>, (ShipIsIdleFilter, Without<Retreat>)>,
}

impl<T: ShipBehaviorData + 'static> IdleShips<'_, '_, T> {
    /// Returns all ships which should decide what to do next. They won't be returned again for a while, which avoids
    /// trying the same thing again every single tick in case it cannot be done.
    ///
    /// The first ships get the best jobs, so they need to be processed in the same order on every machine. That's why they
    /// are sorted by their persistent id: Entities are different every time a universe is loaded.
    pub fn take_due(&mut self) -> Vec<IdleShipItem<'_, '_, T>> {
        let now = self.simulation_time.now();

        // TODO: Benchmark this .filter vs a priority queue
        let mut ships: Vec<_> = self
            .ships
            .iter_mut()
            .filter(|x| now.has_passed(x.behavior.next_idle_update))
            .collect();
        ships.sort_unstable_by_key(|x| x.ship.id());

        for ship in &mut ships {
            ship.behavior.next_idle_update =
                now.add_seconds(constants::SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES);
        }
        ships
    }
}
