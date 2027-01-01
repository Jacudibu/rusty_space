use crate::SpriteHandles;
use bevy::prelude::{Added, Entity, Has, Or, Query, RemovedComponents, Res, Sprite};
use common::components::SelectableEntity;
use common::session_data::ShipConfigurationManifest;
use player_input::{EntityIsSelected, InSelectedFleet};

/// Selecting something swaps its image with one that has highlighted corners.
/// It doesn't matter whether that's just the thing itself, or the entire fleet it belongs to.
#[allow(clippy::type_complexity)]
pub fn highlight_selected_entities(
    mut selectables: Query<(
        &SelectableEntity,
        &mut Sprite,
        Has<EntityIsSelected>,
        Has<InSelectedFleet>,
    )>,
    new_selections: Query<Entity, Or<(Added<EntityIsSelected>, Added<InSelectedFleet>)>>,
    mut removed_selections: RemovedComponents<EntityIsSelected>,
    mut left_fleet: RemovedComponents<InSelectedFleet>,
    ship_configurations: Res<ShipConfigurationManifest>,
    sprites: Res<SpriteHandles>,
) {
    let removed = removed_selections.read().chain(left_fleet.read());
    for entity in removed.chain(&new_selections) {
        if let Ok((selectable, mut sprite, is_selected, is_in_fleet)) = selectables.get_mut(entity)
            && let Some(images) = sprites.get(selectable, &ship_configurations)
        {
            images.set_selected(&mut sprite, is_selected || is_in_fleet);
        }
    }
}
