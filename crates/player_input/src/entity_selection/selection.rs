use crate::SelectedFleet;
use crate::entity_selection::components::EntityIsSelected;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Query, ResMut, With};
use common::session_data::FleetId;

/// Changes what's selected, no matter whether the player has clicked on the map or on something in a window.
#[derive(SystemParam)]
pub struct Selection<'w, 's> {
    commands: Commands<'w, 's>,
    selected: Query<'w, 's, Entity, With<EntityIsSelected>>,
    fleet: ResMut<'w, SelectedFleet>,
}

impl Selection<'_, '_> {
    /// Everything that's selected right now. Changes are only visible once the current system is done.
    pub fn iter(&self) -> impl Iterator<Item = Entity> {
        self.selected.iter()
    }

    pub fn add(&mut self, entity: Entity) {
        self.set_fleet(None);
        self.commands.entity(entity).insert(EntityIsSelected {});
    }

    pub fn remove(&mut self, entity: Entity) {
        self.commands.entity(entity).remove::<EntityIsSelected>();
    }

    pub fn clear(&mut self) {
        self.set_fleet(None);
        for entity in &self.selected {
            self.commands.entity(entity).remove::<EntityIsSelected>();
        }
    }

    /// Selects this one, and nothing else.
    pub fn replace_with(&mut self, entity: Entity) {
        self.replace_with_all([entity]);
    }

    /// Selects all of these, and nothing else.
    pub fn replace_with_all(&mut self, entities: impl IntoIterator<Item = Entity>) {
        self.clear();
        for entity in entities {
            self.add(entity);
        }
    }

    pub fn fleet(&self) -> Option<FleetId> {
        self.fleet.get()
    }

    /// Selects this fleet, and nothing else.
    pub fn replace_with_fleet(&mut self, fleet: FleetId) {
        self.clear();
        self.set_fleet(Some(fleet));
    }

    fn set_fleet(&mut self, fleet: Option<FleetId>) {
        if self.fleet.0 != fleet {
            self.fleet.0 = fleet;
        }
    }
}
