use bevy::app::{Plugins, TaskPoolPlugin};
use bevy::prelude::{App, AppExtStates, Resource, State};
use bevy::state::app::StatesPlugin;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use common::CommonPlugin;
use common::constants;
use common::session_data::{ShipConfigId, ShipConfigurationManifest};
use common::states::ApplicationState;
use common::types::entity_id_map::{FactionIdMap, PlayerIdMap};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;
use game_data::GameData;
use persistence::data::ShipBehaviorSaveData;
use save_games::SaveGamesPlugin;
use std::path::Path;
use std::time::Duration;
use universe_builder::gate_builder::GatePairBuilder;
use universe_builder::sector_builder::SectorBuilder;
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::StationBuilder;

/// Tests are always executed within the directory of their respective crate, so this needs to be absolute.
const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

type AppSetup = Box<dyn FnOnce(&mut App)>;

/// Helps us to quickly build a barebones bevy [App] within tests.
/// TODO: This is more for integration test-stuff. Maybe we need two test crates, one for common stuff and one for simulation+?
#[derive(Default)]
pub struct TestApp {
    app: App,
    pub sectors: SectorBuilder,
    pub gate_pairs: GatePairBuilder,
    pub stations: StationBuilder,
    pub ships: ShipBuilder,
    setups: Vec<AppSetup>,
}

impl TestApp {
    pub fn with_stations(mut self, stations: StationBuilder) -> Self {
        self.stations = stations;
        self
    }
    pub fn with_sectors(mut self, sectors: SectorBuilder) -> Self {
        self.sectors = sectors;
        self
    }
    pub fn with_ships(mut self, ships: ShipBuilder) -> Self {
        self.ships = ships;
        self
    }

    pub fn gate_pairs(mut self, gate_pairs: GatePairBuilder) -> Self {
        self.gate_pairs = gate_pairs;
        self
    }

    /// Adds a single ship which isn't rotated and belongs to its own faction.
    pub fn add_ship(
        &mut self,
        config: ShipConfigId,
        position: LocalHexPosition,
        name: &str,
        behavior: ShipBehaviorSaveData,
    ) {
        self.ships.add(
            config,
            position,
            0.0,
            name,
            behavior,
            PersistentFactionId::next(),
        );
    }

    /// Every [App::update] will execute exactly one simulation tick, no matter how much time has actually passed.
    pub fn with_one_tick_per_update(self) -> Self {
        // Loading already advances the time, so doing this any later would result in a random amount of ticks.
        self.with_setup(|app| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / constants::TICKS_PER_SECOND,
            )));
        })
    }

    /// Registers a function which will be executed once everything required by the simulation has been set up,
    /// right before the universe is loaded. Use this to add plugins which depend on states or time.
    pub fn with_setup(mut self, setup: impl FnOnce(&mut App) + 'static) -> Self {
        self.setups.push(Box::new(setup));
        self
    }

    pub fn add_plugins<M>(&mut self, plugins: impl Plugins<M>) -> &mut Self {
        self.app.add_plugins(plugins);
        self
    }

    pub fn insert_resource(&mut self, resource: impl Resource) -> &mut Self {
        self.app.insert_resource(resource);
        self
    }

    /// Transforms the TestApp into a Bevy app, including the minimal set of resources and plugins necessary to run logic.
    pub fn build(mut self) -> App {
        self.app.init_resource::<PrecomputedOrbitDirections>();

        self.app.add_plugins(TaskPoolPlugin::default());
        self.app.add_plugins(StatesPlugin);
        self.app.add_plugins(TimePlugin);
        self.app.add_plugins(CommonPlugin);

        GameData::load(Path::new(GAME_DATA_DIRECTORY), self.app.world_mut()).unwrap();
        use_mock_ship_templates(&mut self.app, PersistentFactionId::next());

        self.app.insert_resource(FactionIdMap::default());
        self.app.insert_resource(PlayerIdMap::default());

        self.app.insert_resource(self.sectors.build());
        self.app.insert_resource(self.gate_pairs.build());
        self.app.insert_resource(self.stations.build());
        self.app.insert_resource(self.ships.build());

        self.app.add_plugins(SaveGamesPlugin);
        for setup in self.setups {
            setup(&mut self.app);
        }
        self.app.insert_state(ApplicationState::LoadingUniverse);

        self.app.finish();

        // Loading is separated into multiple steps, this way we make sure all steps are executed before we proceed.
        while still_loading(&self.app) {
            self.app.update();
        }
        self.app
    }
}

/// Makes this faction the owner of all templates which are used by tests (`MOCK_..._SHIP_CONFIG_ID`).
/// Everyone may have ships like that, so it's only necessary if somebody wants to order them or change their design.
pub fn use_mock_ship_templates(app: &mut App, faction: PersistentFactionId) {
    let world = app.world();
    let (hulls, weapons) = (world.resource(), world.resource());
    let templates = ShipConfigurationManifest::mock_data(faction, hulls, weapons);
    app.insert_resource(templates);
}

fn still_loading(app: &App) -> bool {
    app.world()
        .get_resource::<State<ApplicationState>>()
        .unwrap()
        .get()
        == &ApplicationState::LoadingUniverse
}
