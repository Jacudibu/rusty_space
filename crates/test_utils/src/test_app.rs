use bevy::app::{Plugins, TaskPoolPlugin};
use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::ecs::system::SystemState;
use bevy::prelude::{App, AppExtStates, Resource, State};
use bevy::state::app::StatesPlugin;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use common::CommonPlugin;
use common::constants;
use common::session_data::ship_configs::ShipDesign;
use common::session_data::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
};
use common::states::ApplicationState;
use common::types::entity_id_map::{FactionIdMap, PlayerIdMap};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentCargoCrateId, PersistentFactionId, PersistentWreckId,
};
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;
use common::types::ship_role::ShipRole;
use common::types::universe_seed::UniverseSeed;
use game_data::{
    GameData, ItemId, REFINED_METALS_ITEM_ID, ShipHullId, ShipHullManifest, ShipModuleId,
    WAFER_ITEM_ID,
};
use map_generation::CurrentMap;
use persistence::data::{
    CargoCrateSaveData, EvilGateSaveData, GatePairSaveData, InventorySaveData, SaveDataCollection,
    ShipBehaviorSaveData, UnexploredGateSaveData, WreckSaveData,
};
use save_games::SaveGamesPlugin;
use std::iter::repeat;
use std::path::Path;
use std::time::Duration;
use universe_builder::gate_builder::GatePairBuilder;
use universe_builder::sector_builder::SectorBuilder;
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::StationBuilder;

/// Tests are always executed within the directory of their respective crate, so this needs to be absolute.
const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

/// What's left of every wreck that's part of a test, no matter which ship it was.
pub const WRECK_PARTS: [(ItemId, u32); 2] = [(REFINED_METALS_ITEM_ID, 20), (WAFER_ITEM_ID, 15)];

type AppSetup = Box<dyn FnOnce(&mut App)>;

/// Helps us to quickly build a barebones bevy [App] within tests.
/// TODO: This is more for integration test-stuff. Maybe we need two test crates, one for common stuff and one for simulation+?
#[derive(Default)]
pub struct TestApp {
    app: App,
    pub sectors: SectorBuilder,
    pub gate_pairs: GatePairBuilder,
    pub unexplored_gates: Vec<UnexploredGateSaveData>,
    pub stations: StationBuilder,
    pub ships: ShipBuilder,
    pub evil_gates: Vec<EvilGateSaveData>,
    pub cargo_crates: Vec<CargoCrateSaveData>,
    pub wrecks: Vec<WreckSaveData>,
    setups: Vec<AppSetup>,
    is_multi_threaded: bool,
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

    /// Runs systems at the same time, just like the real game does.
    ///
    /// By default, they run one after another, because there's so little to do in most tests that distributing it to
    /// threads takes longer than doing it. But that's always the same order, so it hides systems which only work by
    /// accident. Use this for every test that checks whether the same universe always has the same future.
    pub fn with_threads(mut self) -> Self {
        self.is_multi_threaded = true;
        self
    }

    /// Replaces all sectors and gates with a random map. This faction owns the first sector.
    pub fn with_random_map(mut self, seed: u64, owner: PersistentFactionId) -> Self {
        self.insert_resource(UniverseSeed::from_seed(seed));
        self.with_setup(move |app| {
            let world = app.world_mut();
            let mut next_ids = NextPersistentIds::after_building_universe();
            let mut state = SystemState::<CurrentMap>::new(world);
            let map = state.get(world).unwrap();
            let start = map.generator().create_start(Some(owner), &mut next_ids);
            world.insert_resource(next_ids);
            world.insert_resource(SaveDataCollection {
                data: vec![start.sector],
            });
            world.insert_resource(SaveDataCollection::<GatePairSaveData> { data: Vec::new() });
            world.insert_resource(SaveDataCollection {
                data: start.unexplored_gates,
            });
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

    pub fn add_cargo_crate(&mut self, position: LocalHexPosition, items: Vec<(ItemId, u32)>) {
        self.cargo_crates.push(CargoCrateSaveData {
            id: PersistentCargoCrateId::next(),
            position,
            inventory: InventorySaveData { items },
        });
    }

    /// A wreck that nobody has touched yet.
    pub fn add_wreck(
        &mut self,
        config_id: ShipConfigId,
        position: LocalHexPosition,
        items: Vec<(ItemId, u32)>,
    ) {
        self.wrecks.push(WreckSaveData {
            id: PersistentWreckId::next(),
            config_id,
            position,
            rotation: 0.0,
            tugged_by: None,
            pulled_by: None,
            parts: WRECK_PARTS.into(),
            inventory: InventorySaveData { items },
        });
    }

    /// Transforms the TestApp into a Bevy app, including the minimal set of resources and plugins necessary to run logic.
    pub fn build(mut self) -> App {
        self.app.init_resource::<PrecomputedOrbitDirections>();
        self.app.init_resource::<MapSettings>();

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
        self.app.insert_resource(SaveDataCollection {
            data: self.unexplored_gates,
        });
        self.app.insert_resource(SaveDataCollection {
            data: self.evil_gates,
        });
        self.app.insert_resource(self.stations.build());
        self.app.insert_resource(self.ships.build());
        self.app.insert_resource(SaveDataCollection {
            data: self.cargo_crates,
        });
        self.app
            .insert_resource(SaveDataCollection { data: self.wrecks });

        self.app.add_plugins(SaveGamesPlugin);
        for setup in self.setups {
            setup(&mut self.app);
        }
        if !self.app.world().contains_resource::<UniverseSeed>() {
            self.app.insert_resource(UniverseSeed::from_seed(42));
        }
        if !self.app.world().contains_resource::<NextPersistentIds>() {
            let next_ids = NextPersistentIds::after_building_universe();
            self.app.insert_resource(next_ids);
        }
        self.app.insert_state(ApplicationState::LoadingUniverse);

        self.app.finish();
        if !self.is_multi_threaded {
            let mut schedules = self.app.world_mut().resource_mut::<Schedules>();
            for (_, schedule) in schedules.iter_mut() {
                schedule.set_executor(SingleThreadedExecutor::new());
            }
        }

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
    let (hulls, modules) = (world.resource(), world.resource());
    let templates = ShipConfigurationManifest::mock_data(faction, hulls, modules);
    app.insert_resource(templates);
    let someone_else = PersistentFactionId::next();
    add_ship_template(app, FIGHTER_SHIP_CONFIG_ID, someone_else, FIGHTER, 100);
    add_ship_template(app, TUG_SHIP_CONFIG_ID, someone_else, TUG, 0);
}

/// A small, armed ship that's always available. It never shows up as somebody's template.
pub const FIGHTER_SHIP_CONFIG_ID: ShipConfigId = ShipConfigId::from_name("mock_fighter");
const FIGHTER: &[&str] = &["fighter", "kinetic_gun", "kinetic_gun", "shield_generator"];

/// A small ship with a tractor beam, which isn't anybody's template either.
pub const TUG_SHIP_CONFIG_ID: ShipConfigId = ShipConfigId::from_name("mock_tug");
const TUG: &[&str] = &["fighter", "tractor_beam"];

/// # Arguments
/// - `parts`: The hull, and a module for every slot. Those at the end may be missing.
pub fn add_ship_template(
    app: &mut App,
    id: ShipConfigId,
    owner: PersistentFactionId,
    parts: &[&str],
    ammunition: u32,
) {
    let world = app.world_mut();
    let hull = ShipHullId::from_name(&format!("ship_hull_{}", parts[0]));
    let slots = world.resource::<ShipHullManifest>()[&hull].slots.len();
    let modules = parts[1..].iter().map(|x| Some(ShipModuleId::from_name(x)));
    let design = ShipDesign {
        name: parts[0].into(),
        hull,
        modules: modules.chain(repeat(None)).take(slots).collect(),
        ammunition,
        role: ShipRole::HoldPosition.into(),
        icon: Default::default(),
    };
    let ship = ShipConfiguration::new(id, design, world.resource(), world.resource()).unwrap();
    let mut templates = world.resource_mut::<ShipConfigurationManifest>();
    templates.insert(id.id, ShipTemplate::new(owner, ship));
}

fn still_loading(app: &App) -> bool {
    app.world()
        .get_resource::<State<ApplicationState>>()
        .unwrap()
        .get()
        == &ApplicationState::LoadingUniverse
}
