use crate::SpriteHandles;
use bevy::prelude::{Added, Entity, Query, RemovedComponents, Res, Sprite};
use common::components::SelectableEntity;
use common::session_data::ShipConfigurationManifest;
use player_input::EntityIsSelected;

/// Selecting something swaps its image with one that has highlighted corners.
pub fn highlight_selected_entities(
    mut selectables: Query<(&SelectableEntity, &mut Sprite)>,
    new_selections: Query<Entity, Added<EntityIsSelected>>,
    mut removed_selections: RemovedComponents<EntityIsSelected>,
    ship_configurations: Res<ShipConfigurationManifest>,
    sprites: Res<SpriteHandles>,
) {
    for entity in removed_selections.read() {
        if let Ok((selectable, mut sprite)) = selectables.get_mut(entity)
            && let Some(images) = sprites.get(selectable, &ship_configurations)
        {
            images.set_selected(&mut sprite, false);
        }
    }

    for entity in &new_selections {
        if let Ok((selectable, mut sprite)) = selectables.get_mut(entity)
            && let Some(images) = sprites.get(selectable, &ship_configurations)
        {
            images.set_selected(&mut sprite, true);
        }
    }
}
