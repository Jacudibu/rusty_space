use bevy::color::{ColorToComponents, Srgba};
use bevy::prelude::World;
use common::session_data::{Fleets, ShipConfigurationManifest, Wars};
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentFactionId, PersistentPlayerId,
};
use common::types::universe_seed::UniverseSeed;
use persistence::data::{FactionSaveData, PlayerSaveData, SessionSaveData, ShipTemplateSaveData};
use std::time::Duration;

const FACTION_COLOR: Srgba = bevy::color::palettes::css::LIME;

/// Everything in a new universe that isn't located somewhere inside of it: a faction with this id, and its only player.
///
/// Only call this once everything else in there has got its id.
pub fn create_session(
    world: &World,
    faction: PersistentFactionId,
    seed: UniverseSeed,
    map_settings: MapSettings,
) -> SessionSaveData {
    let player = PersistentPlayerId::next();
    let mut templates = ShipConfigurationManifest::default();
    templates.add_starting_templates(faction, world.resource(), world.resource());

    SessionSaveData {
        simulation_time: Duration::ZERO,
        tick: 0,
        seed,
        map_settings,
        next_ids: NextPersistentIds::after_building_universe(),
        factions: vec![FactionSaveData {
            id: faction,
            name: "Player Faction".into(),
            players: vec![player],
            color: FACTION_COLOR.to_f32_array(),
        }],
        players: vec![PlayerSaveData {
            id: player,
            name: "Player".into(),
        }],
        local_player_faction: Some(faction),
        fleets: Fleets::default(),
        wars: Wars::default(),
        ship_templates: ShipTemplateSaveData::from_manifest(&templates),
    }
}
