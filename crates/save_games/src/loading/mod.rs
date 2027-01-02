use self::references::PendingReferences;
use self::spawning::{
    CurrentStep, spawn_all, spawn_cargo_crate_from_save_data, spawn_evil_gate_from_save_data,
    spawn_gates_from_save_data, spawn_sector_from_save_data, spawn_ship_from_save_data,
    spawn_station_from_save_data, spawn_unexplored_gate_from_save_data, spawn_wreck_from_save_data,
};
use bevy::app::{App, Plugin, Update};
use bevy::prelude::{
    AppExtStates, Commands, IntoScheduleConfigs, NextState, OnEnter, OnExit, Res, ResMut, Resource,
    State, state_changed,
};
use bevy::prelude::{SubStates, in_state};
use common::commands::SendSignalCommand;
use common::session_data::ShipConfigurationManifest;
use common::states::ApplicationState;
use common::types::entity_id_map::{
    AsteroidIdMap, CargoCrateIdMap, CelestialIdMap, ConstructionSiteIdMap, EvilGateIdMap,
    FactionIdMap, GateIdMap, GeneratorIdMap, PlayerIdMap, SectorIdMap, ShipIdMap, StationIdMap,
    WreckIdMap,
};
use persistence::data::{
    CargoCrateSaveData, EvilGateSaveData, GatePairSaveData, SaveDataCollection, SectorSaveData,
    ShipSaveData, StationSaveData, UnexploredGateSaveData, WreckSaveData,
};

mod references;
mod session;
mod spawning;

pub use session::load_universe;
pub use spawning::{LoadingBudget, MinStepDuration};

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(ApplicationState = ApplicationState::LoadingUniverse)]
pub enum LoadingState {
    #[default]
    Initialize,
    Sectors,
    Gates,
    UnexploredGates,
    EvilGates,
    Stations,
    Ships,
    CargoCrates,
    Wrecks,
    References,
    Done,
}

impl LoadingState {
    /// Returns the state that should be executed after this state.
    fn next(&self) -> LoadingState {
        match self {
            LoadingState::Initialize => LoadingState::Sectors,
            LoadingState::Sectors => LoadingState::Gates,
            LoadingState::Gates => LoadingState::UnexploredGates,
            LoadingState::UnexploredGates => LoadingState::EvilGates,
            LoadingState::EvilGates => LoadingState::Stations,
            LoadingState::Stations => LoadingState::Ships,
            LoadingState::Ships => LoadingState::CargoCrates,
            LoadingState::CargoCrates => LoadingState::Wrecks,
            LoadingState::Wrecks => LoadingState::References,
            LoadingState::References => LoadingState::Done,
            LoadingState::Done => panic!("We are already done, there is no next state!"),
        }
    }
}

/// Parses save data into entities.
pub(crate) struct LoadingPlugin;
impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<LoadingState>();
        app.init_resource::<LoadingBudget>();
        app.init_resource::<MinStepDuration>();
        app.init_resource::<CurrentStep>();
        app.init_resource::<LoadingProgress>();
        // Some systems don't care about whether there's a universe, so they need to have these in the main menu as well
        app.init_resource::<FactionIdMap>();
        app.init_resource::<PlayerIdMap>();
        app.init_resource::<ShipConfigurationManifest>();
        app.add_systems(
            Update,
            CurrentStep::restart.run_if(state_changed::<LoadingState>),
        );
        app.add_systems(
            Update,
            (
                (session::restore_session, init)
                    .chain()
                    .run_if(in_state(LoadingState::Initialize))
                    .run_if(CurrentStep::has_taken_long_enough),
                spawn_all(spawn_sector_from_save_data).run_if(in_state(LoadingState::Sectors)),
                spawn_all(spawn_gates_from_save_data).run_if(in_state(LoadingState::Gates)),
                spawn_all(spawn_unexplored_gate_from_save_data)
                    .run_if(in_state(LoadingState::UnexploredGates)),
                spawn_all(spawn_evil_gate_from_save_data).run_if(in_state(LoadingState::EvilGates)),
                spawn_all(spawn_station_from_save_data).run_if(in_state(LoadingState::Stations)),
                spawn_all(spawn_ship_from_save_data).run_if(in_state(LoadingState::Ships)),
                spawn_all(spawn_cargo_crate_from_save_data)
                    .run_if(in_state(LoadingState::CargoCrates)),
                spawn_all(spawn_wreck_from_save_data).run_if(in_state(LoadingState::Wrecks)),
                references::restore_references
                    .run_if(in_state(LoadingState::References))
                    .run_if(CurrentStep::has_taken_long_enough),
                done.run_if(in_state(LoadingState::Done))
                    .run_if(CurrentStep::has_taken_long_enough),
            )
                .after(CurrentStep::restart),
        );

        app.add_message::<SendSignalCommand>();
        app.add_systems(
            OnEnter(ApplicationState::InGame),
            references::resend_signals,
        );
        app.add_systems(OnExit(ApplicationState::InGame), session::unload_universe);
    }
}

/// How much of the current universe has been spawned so far.
#[derive(Resource, Default)]
pub struct LoadingProgress {
    spawned: usize,
    total: usize,
}

impl LoadingProgress {
    /// Goes from 0.0 to 1.0.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 1.0;
        }
        self.spawned as f32 / self.total as f32
    }
}

/// The first step during loading. This is where we initialize our resources.
#[allow(clippy::too_many_arguments)]
fn init(
    mut commands: Commands,
    state: Res<State<LoadingState>>,
    mut next_state: ResMut<NextState<LoadingState>>,
    sectors: Res<SaveDataCollection<SectorSaveData>>,
    gates: Res<SaveDataCollection<GatePairSaveData>>,
    unexplored_gates: Res<SaveDataCollection<UnexploredGateSaveData>>,
    evil_gates: Res<SaveDataCollection<EvilGateSaveData>>,
    stations: Res<SaveDataCollection<StationSaveData>>,
    ships: Res<SaveDataCollection<ShipSaveData>>,
    cargo_crates: Res<SaveDataCollection<CargoCrateSaveData>>,
    wrecks: Res<SaveDataCollection<WreckSaveData>>,
) {
    commands.insert_resource(SectorIdMap::default());
    commands.insert_resource(AsteroidIdMap::default());
    commands.insert_resource(CelestialIdMap::default());
    commands.insert_resource(EvilGateIdMap::default());
    commands.insert_resource(GateIdMap::default());
    commands.insert_resource(GeneratorIdMap::default());
    commands.insert_resource(StationIdMap::default());
    commands.insert_resource(ConstructionSiteIdMap::default());
    commands.insert_resource(ShipIdMap::default());
    commands.insert_resource(CargoCrateIdMap::default());
    commands.insert_resource(WreckIdMap::default());

    commands.insert_resource(PendingReferences::default());

    commands.insert_resource(LoadingProgress {
        spawned: 0,
        total: sectors.data.len()
            + gates.data.len()
            + unexplored_gates.data.len()
            + evil_gates.data.len()
            + stations.data.len()
            + ships.data.len()
            + cargo_crates.data.len()
            + wrecks.data.len(),
    });

    next_state.set(state.next());
}

/// The final step during loading.
/// We are cleaning up any temporary data that's been constructed during the loading process here.
fn done(mut commands: Commands, mut next_state: ResMut<NextState<ApplicationState>>) {
    commands.remove_resource::<PendingReferences>();

    commands.remove_resource::<SaveDataCollection<SectorSaveData>>();
    commands.remove_resource::<SaveDataCollection<GatePairSaveData>>();
    commands.remove_resource::<SaveDataCollection<UnexploredGateSaveData>>();
    commands.remove_resource::<SaveDataCollection<EvilGateSaveData>>();
    commands.remove_resource::<SaveDataCollection<StationSaveData>>();
    commands.remove_resource::<SaveDataCollection<ShipSaveData>>();
    commands.remove_resource::<SaveDataCollection<CargoCrateSaveData>>();
    commands.remove_resource::<SaveDataCollection<WreckSaveData>>();

    next_state.set(ApplicationState::InGame);
}
