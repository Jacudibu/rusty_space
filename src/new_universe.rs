use crate::settings::{Settings, UniverseKind};
use crate::{random_universe, test_universe};
use bevy::app::{App, Plugin};
use bevy::prelude::{Name, Startup, World, info};
use common::components::{Faction, LocalPlayerFaction, Player};
use common::session_data::ShipConfigurationManifest;
use common::types::entity_id_map::{FactionIdMap, PlayerIdMap};
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentFactionId, PersistentPlayerId,
};
use common::types::universe_seed::UniverseSeed;
use std::hash::{BuildHasher, RandomState};

/// Creates the universe every game starts with, unless somebody loads another one.
pub struct NewUniversePlugin;
impl Plugin for NewUniversePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, create_new_universe);
    }
}

pub fn create_new_universe(world: &mut World) {
    let player_faction = spawn_player_faction(world);
    let mut templates = ShipConfigurationManifest::default();
    templates.add_starting_templates(player_faction, world.resource(), world.resource());
    world.insert_resource(templates);

    let settings = world.resource::<Settings>().clone();
    match settings.universe {
        UniverseKind::Random { seed } => {
            let seed = seed.unwrap_or_else(choose_seed);
            info!("The seed of this universe is {seed}");
            world.insert_resource(UniverseSeed::from_seed(seed));
            random_universe::create(world, player_faction);
        }
        UniverseKind::Test => {
            world.insert_resource(UniverseSeed::from_seed(42));
            test_universe::create(world, player_faction, &settings);
            world.insert_resource(NextPersistentIds::after_building_universe());
        }
    }
}

/// Nobody needs to end up with the same one, but it should be short enough to share it with others.
fn choose_seed() -> u64 {
    RandomState::new().hash_one(()) >> 32
}

fn spawn_player_faction(world: &mut World) -> PersistentFactionId {
    let player_id = PersistentPlayerId::next();
    let faction_id = PersistentFactionId::next();
    world.insert_resource(LocalPlayerFaction { faction_id });

    let faction_entity = world
        .spawn((
            Name::new("Player Faction"),
            Faction {
                faction_id,
                faction_color: bevy::color::palettes::css::LIME.into(),
                players: vec![player_id],
            },
        ))
        .id();

    let mut faction_id_map = FactionIdMap::default();
    faction_id_map.insert(faction_id, faction_entity.into());
    world.insert_resource(faction_id_map);

    let player_entity = world
        .spawn((Name::new("Player"), Player { player_id }))
        .id();

    let mut player_id_map = PlayerIdMap::default();
    player_id_map.insert(player_id, player_entity.into());
    world.insert_resource(player_id_map);

    faction_id
}
