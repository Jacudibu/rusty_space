//! Creates the universe players have asked for.

mod exchange_string;
mod presets;
mod session;
mod settings;
mod starting_base;

pub use exchange_string::{InvalidExchangeString, export_settings, import_settings};
pub use presets::MapPreset;
pub use session::create_session;
pub use settings::{MAX_SHIPS_PER_KIND, MAX_STATION_SIZE, NewGameSettings, StartingBase};
pub use starting_base::{StartingShip, StartingStation};

use bevy::app::{App, Last, Plugin};
use bevy::ecs::system::SystemState;
use bevy::log::info;
use bevy::prelude::{IntoScheduleConfigs, Message, Messages, World, in_state, on_message};
use common::states::ApplicationState;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::universe_seed::UniverseSeed;
use map_generation::MapResources;
use persistence::data::UniverseSaveData;
use save_games::load_universe;
use std::hash::{BuildHasher, RandomState};

/// Leaves the main menu, and starts a new game. Ignored if there already is one.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct StartNewGameCommand(pub NewGameSettings);

/// Executes [StartNewGameCommand]s.
pub struct NewGamePlugin;
impl Plugin for NewGamePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartNewGameCommand>().add_systems(
            Last,
            start_new_game
                .run_if(in_state(ApplicationState::Menu))
                .run_if(on_message::<StartNewGameCommand>),
        );
    }
}

fn start_new_game(world: &mut World) {
    let mut commands = world.resource_mut::<Messages<StartNewGameCommand>>();
    if let Some(StartNewGameCommand(settings)) = commands.drain().last() {
        let universe = create_random_universe(world, &settings);
        load_universe(world, universe);
    }
}

/// Nobody needs to end up with the same one, but it should be short enough to share it with others.
pub fn choose_seed() -> u64 {
    RandomState::new().hash_one(()) >> 32
}

/// A random map, a colony, and a few ships that are just enough to grow on their own. Unless the player wants to have more.
pub fn create_random_universe(world: &mut World, settings: &NewGameSettings) -> UniverseSaveData {
    let seed = UniverseSeed::from_seed(settings.seed);
    info!("The seed of this universe is {seed}");
    let faction = PersistentFactionId::next();

    let mut state = SystemState::<MapResources>::new(world);
    let resources = state
        .get(world)
        .expect("Everything required to generate a map should be there by now");
    let map = resources.generator(seed, &settings.map);

    let mut stations = starting_base::create_stations(&map, &settings.base, faction);
    let ships = starting_base::create_ships(&map, &settings.base, faction);
    // The builders have their own ids
    let mut session = create_session(world, faction, seed, settings.map.clone());
    let owner = settings.base.has_stations().then_some(faction);
    let start = map.create_start(owner, &mut session.next_ids);
    let mut colony = starting_base::create_colony(start.home_planet, world.resource(), faction);
    // Its planet didn't exist any earlier, so the other stations already have their ids
    colony.id = session.next_ids.station();
    stations.push(colony);

    UniverseSaveData {
        session,
        sectors: vec![start.sector],
        gate_pairs: Vec::new(),
        unexplored_gates: start.unexplored_gates,
        evil_gates: Vec::new(),
        stations,
        ships,
        cargo_crates: Vec::new(),
        wrecks: Vec::new(),
    }
}
