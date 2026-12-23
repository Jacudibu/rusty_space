use crate::simulation_time::SimulationTimestamp;
use crate::types::ship_behaviors::ShipBehaviorData;
use bevy::prelude::Component;
use std::ops::{Deref, DerefMut};

/// A ShipTask can be attached to ship entities in order to have them do stuff.
#[derive(Component)]
pub struct ShipBehavior<T: ShipBehaviorData> {
    /// The [SimulationTimestamp] at which we search for a new task.
    pub next_idle_update: SimulationTimestamp,

    /// The data for our behavior.
    data: T,
}

impl<T: ShipBehaviorData> ShipBehavior<T> {
    /// Use [SimulationTimestamp::MIN] to force an update during the next tick.
    pub fn new(data: T, next_idle_update: SimulationTimestamp) -> Self {
        Self {
            data,
            next_idle_update,
        }
    }
}

impl<T: ShipBehaviorData> Deref for ShipBehavior<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl<T: ShipBehaviorData> DerefMut for ShipBehavior<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}
