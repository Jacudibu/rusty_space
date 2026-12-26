use crate::EntityIsSelected;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With};
use common::components::task_queue::TaskQueue;
use common::components::{LocalPlayerFaction, Owner, Ship};

/// All ships that are selected and listen to the player.
#[derive(SystemParam)]
pub struct SelectedShips<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    ships: Query<
        'w,
        's,
        (Entity, &'static Ship, &'static Owner, &'static TaskQueue),
        With<EntityIsSelected>,
    >,
}

impl SelectedShips<'_, '_> {
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &Ship, &TaskQueue)> {
        self.ships
            .iter()
            .filter(|(_, _, owner, _)| self.faction.owns(owner))
            .map(|(entity, ship, _, queue)| (entity, ship, queue))
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
}
