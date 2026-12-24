use bevy::prelude::{Added, Or, Query, Res, Sprite};
use common::components::{Faction, Owner};
use common::constants::BevyResult;
use common::types::entity_id_map::FactionIdMap;

#[allow(clippy::type_complexity)]
pub fn use_colors_of_owning_factions(
    new_entities: Query<(&mut Sprite, &Owner), Or<(Added<Sprite>, Added<Owner>)>>,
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
