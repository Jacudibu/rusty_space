use crate::save_files::SavedUntil;
use bevy::color::{ColorToComponents, Srgba};
use bevy::log::error;
use bevy::prelude::{
    Commands, Entity, Name, NextState, Or, Query, Res, ResMut, Time, Virtual, With, World,
};
use common::components::celestials::Celestial;
use common::components::{
    Asteroid, CargoCrate, ConstructionSite, EvilGate, Faction, Gate, GateConnection, Generator,
    LocalPlayerFaction, Player, Sector, Ship, Station, Wreck,
};
use common::session_data::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
};
use common::simulation_time::SimulationTime;
use common::states::ApplicationState;
use common::types::entity_id_map::{FactionIdMap, PlayerIdMap};
use game_data::{ShipHullManifest, ShipModuleManifest};
use persistence::data::{
    SaveDataCollection, SessionSaveData, ShipTemplateSaveData, UniverseSaveData,
};

/// Leaves the current universe and starts to load another one, which is going to take a couple of frames.
/// Once that's done, we'll be back in [ApplicationState::InGame].
///
/// Works from within another universe as well as from the main menu, but not while there's already something loading.
pub fn load_universe(world: &mut World, data: UniverseSaveData) {
    fn insert_collection<T: Send + Sync + 'static>(world: &mut World, mut data: Vec<T>) {
        // Loading always starts with the last element
        data.reverse();
        world.insert_resource(SaveDataCollection { data });
    }

    // Whoever has read it from a file is going to change that
    world.insert_resource(SavedUntil(None));
    world.insert_resource(data.session);
    insert_collection(world, data.sectors);
    insert_collection(world, data.gate_pairs);
    insert_collection(world, data.unexplored_gates);
    insert_collection(world, data.evil_gates);
    insert_collection(world, data.stations);
    insert_collection(world, data.ships);
    insert_collection(world, data.cargo_crates);
    insert_collection(world, data.wrecks);

    world
        .resource_mut::<NextState<ApplicationState>>()
        .set(ApplicationState::LoadingUniverse);
}

/// Despawns everything that's going to be spawned again whilst loading a universe.
#[allow(clippy::type_complexity)]
pub(crate) fn unload_universe(
    mut commands: Commands,
    entities: Query<
        Entity,
        Or<(
            With<Asteroid>,
            With<CargoCrate>,
            With<Celestial>,
            With<ConstructionSite>,
            With<EvilGate>,
            With<Faction>,
            With<Gate>,
            With<GateConnection>,
            With<Generator>,
            With<Player>,
            With<Sector>,
            With<Ship>,
            With<Station>,
            With<Wreck>,
        )>,
    >,
    mut time: ResMut<Time<Virtual>>,
) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }

    // The next universe always starts unpaused
    time.unpause();
}

/// There's no session data when starting a new universe, in which case all of this has already been set up.
pub(crate) fn restore_session(
    mut commands: Commands,
    session: Option<Res<SessionSaveData>>,
    ship_hulls: Res<ShipHullManifest>,
    ship_modules: Res<ShipModuleManifest>,
) {
    let Some(session) = session else {
        return;
    };

    commands.insert_resource(session.next_ids.clone());
    commands.insert_resource(session.fleets.clone());
    commands.insert_resource(session.wars.clone());
    commands.insert_resource(session.seed);
    commands.insert_resource(session.map_settings.clone());
    commands.insert_resource(SimulationTime::restore(
        session.simulation_time,
        session.tick,
    ));

    if let Some(faction_id) = session.local_player_faction {
        commands.insert_resource(LocalPlayerFaction { faction_id });
    }

    let mut faction_id_map = FactionIdMap::default();
    for data in &session.factions {
        let entity = commands
            .spawn((
                Name::new(data.name.clone()),
                Faction {
                    faction_id: data.id,
                    players: data.players.clone(),
                    faction_color: Srgba::from_f32_array(data.color).into(),
                },
            ))
            .id();
        faction_id_map.insert(data.id, entity.into());
    }
    commands.insert_resource(faction_id_map);

    let mut player_id_map = PlayerIdMap::default();
    for data in &session.players {
        let entity = commands
            .spawn((Name::new(data.name.clone()), Player { player_id: data.id }))
            .id();
        player_id_map.insert(data.id, entity.into());
    }
    commands.insert_resource(player_id_map);

    let mut ship_configurations = ShipConfigurationManifest::default();
    for data in &session.ship_templates {
        if let Some(template) = restore_ship_template(data, &ship_hulls, &ship_modules) {
            ship_configurations.insert(data.id, template);
        }
    }
    commands.insert_resource(ship_configurations);

    commands.remove_resource::<SessionSaveData>();
}

fn restore_ship_template(
    data: &ShipTemplateSaveData,
    ship_hulls: &ShipHullManifest,
    ship_modules: &ShipModuleManifest,
) -> Option<ShipTemplate> {
    let mut versions = data.versions.iter().filter_map(|(version, design)| {
        let id = ShipConfigId {
            id: data.id,
            version: *version,
        };
        ShipConfiguration::new(id, design.clone(), ship_hulls, ship_modules)
            .inspect_err(|error| error!("Unable to restore {id:?}: {error}"))
            .ok()
    });

    let mut template = ShipTemplate::new(data.owner, versions.next()?);
    for version in versions {
        template.add_as_latest(version);
    }
    template.is_deleted = data.is_deleted;
    Some(template)
}
