use crate::entity_selection::components::EntityIsSelected;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Query, With};

/// Changes what's selected, no matter whether the player has clicked on the map or on something in a window.
#[derive(SystemParam)]
pub struct Selection<'w, 's> {
    commands: Commands<'w, 's>,
    selected: Query<'w, 's, Entity, With<EntityIsSelected>>,
}

impl Selection<'_, '_> {
    /// Everything that's selected right now. Changes are only visible once the current system is done.
    pub fn iter(&self) -> impl Iterator<Item = Entity> {
        self.selected.iter()
    }

    pub fn add(&mut self, entity: Entity) {
        self.commands.entity(entity).insert(EntityIsSelected {});
    }

    pub fn remove(&mut self, entity: Entity) {
        self.commands.entity(entity).remove::<EntityIsSelected>();
    }

    pub fn clear(&mut self) {
        for entity in &self.selected {
            self.commands.entity(entity).remove::<EntityIsSelected>();
        }
    }

    /// Selects this one, and nothing else.
    pub fn replace_with(&mut self, entity: Entity) {
        self.clear();
        self.add(entity);
    }
}
