use bevy::prelude::{Added, Changed, Or, Query, RemovedComponents, Res, Sprite, Without};
use common::components::{Faction, Owner};
use common::constants::{BevyResult, NEUTRAL_COLOR};
use common::types::entity_id_map::FactionIdMap;

#[allow(clippy::type_complexity)]
pub fn use_colors_of_owning_factions(
    new_entities: Query<(&mut Sprite, &Owner), Or<(Added<Sprite>, Changed<Owner>)>>,
    factions: Query<&Faction>,
    faction_id_map: Res<FactionIdMap>,
) -> BevyResult {
    for (mut sprite, owner) in new_entities {
        let faction = factions.get(
            faction_id_map
                .get_entity(&owner.faction_id)
                .expect("FactionIds should always be mappable")
                .into(),
        )?;
        sprite.color = faction.faction_color;
    }

    Ok(())
}

/// Only generators ever lose their owner.
pub fn use_neutral_color_without_owner(
    mut neutral_entities: Query<&mut Sprite, Without<Owner>>,
    mut lost_owners: RemovedComponents<Owner>,
) {
    for entity in lost_owners.read() {
        if let Ok(mut sprite) = neutral_entities.get_mut(entity) {
            sprite.color = NEUTRAL_COLOR;
        }
    }
}
