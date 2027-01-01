use bevy::DefaultPlugins;
use bevy::app::Plugins;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::{
    App, AppExit, IntoScheduleConfigs, OnEnter, PluginGroup, Window, WindowPlugin, World, error,
    run_once,
};
use common::states::ApplicationState;
use game_data::GameData;
use graphics::{GraphicsPlugin, SpriteHandles};
use gui::GuiPlugin;
use multiplayer::{GameVersion, MultiplayerCommand, MultiplayerPlugin, PlayerName};
use new_game::NewGamePlugin;
use save_games::{MinStepDuration, SaveGamesPlugin};
use settings::{Settings, UniverseKind};
use std::error::Error;
use std::time::Duration;

mod first_universe;
mod settings;
mod test_colonies;
mod test_universe;
mod test_war;

fn main() -> AppExit {
    if std::env::args().any(|x| x == "--help") {
        println!("{}", settings::USAGE);
        return AppExit::Success;
    }

    let settings = match Settings::from_arguments(std::env::args().skip(1)) {
        Ok(settings) => settings,
        Err(message) => {
            eprintln!("{message}\n\n{}", settings::USAGE);
            return AppExit::error();
        }
    };

    let default_plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: get_window_title(&settings),
            ..Default::default()
        }),
        ..Default::default()
    });

    match create_app(settings, default_plugins) {
        Ok(mut app) => app.run(),
        Err(error) => {
            error!("{error}");
            AppExit::error()
        }
    }
}

/// Fails if there's something wrong with our assets.
fn create_app<M>(
    settings: Settings,
    default_plugins: impl Plugins<M>,
) -> Result<App, Box<dyn Error>> {
    let mut app = App::new();
    if !cfg!(debug_assertions) {
        // By default, any error returned by a system and any panic within one crashes the game.
        // That's great to notice them during development, but players should be able to keep playing (and saving).
        app.set_error_handler(bevy::ecs::error::error);
    }

    app.add_plugins(default_plugins);

    if let Some(command) = settings.multiplayer.clone() {
        let state = match command {
            MultiplayerCommand::Join(_) => ApplicationState::Menu,
            _ => ApplicationState::InGame,
        };
        app.add_systems(
            OnEnter(state),
            (move |world: &mut World| {
                world.write_message(command.clone());
            })
            .run_if(run_once),
        );
    }

    if let Some(name) = settings.player_name.clone() {
        app.insert_resource(PlayerName(name));
    }

    if settings.slow_loading {
        app.insert_resource(MinStepDuration(Duration::from_secs(2)));
    }

    let asset_directory = FileAssetReader::get_base_path().join("assets");
    let data_directory = asset_directory.join("data");
    GameData::load(&data_directory, app.world_mut())?;
    let version = GameVersion::new(env!("GAME_VERSION"), &data_directory)?;
    SpriteHandles::load(&asset_directory, &mut app)?;
    app.insert_resource(settings);

    app.add_plugins((
        common::CommonPlugin,
        GraphicsPlugin,
        GuiPlugin,
        MultiplayerPlugin { version },
        SaveGamesPlugin,
        ship_ai::ShipAiPlugin,
        player_commands::PlayerCommandsPlugin,
        player_input::PlayerInputPlugin,
        simulation::plugin::SimulationPlugin,
        NewGamePlugin,
        first_universe::FirstUniversePlugin,
    ));

    Ok(app)
}

fn get_window_title(settings: &Settings) -> String {
    let config = if cfg!(debug_assertions) {
        "DEBUG"
    } else {
        "RELEASE"
    };

    match settings.first_universe {
        Some(UniverseKind::Test) => format!("{} ships [{config}]", settings.total_ships()),
        _ => format!("Rusty Space [{config}]"),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::asset::AssetMode;
    use bevy::ecs::error::{BevyError, ErrorContext, FallbackErrorHandler};
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::log::LogPlugin;
    use bevy::prelude::{
        AssetPlugin, AssetServer, Component, Entity, Image, IntoScheduleConfigs, KeyCode,
        NextState, PreUpdate, Query, Res, ResMut, Resource, State, Vec2, With,
    };
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{RenderCreation, WgpuSettings};
    use bevy::time::TimeUpdateStrategy;
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;
    use bevy_egui::{EguiContext, EguiInput, EguiPreUpdateSet, EguiPrimaryContextPass, egui};
    use common::components::task_queue::TaskQueue;
    use common::components::{Gate, GateConnection, Sector, SelectableEntity, Ship, Station};
    use common::states::MouseCursorOverUiState;
    use common::types::map_settings::{MapSettings, Percentage};
    use common::types::universe_seed::UniverseSeed;
    use gui::QuicksavePath;
    use multiplayer::MultiplayerStatus;
    use new_game::{NewGameSettings, StartNewGameCommand};
    use player_input::{ConstructionMode, EntityIsSelected};
    use rstest::rstest;
    use save_games::SaveFileStatus;

    #[derive(Resource, Default)]
    struct DrawnUiFrames(u32);

    /// There's no way to provide egui with an event loop if there's no window.
    /// Everything else should run just fine.
    fn panic_unless_window_is_required(error: BevyError, context: ErrorContext) {
        let system = context.name().to_string();
        if !system.contains("bevy_egui::input::WindowToEguiContextMap") {
            bevy::ecs::error::panic(error, context);
        }
    }

    /// The entire game, but without a window or a graphics card.
    fn create_headless_app(first_universe: Option<UniverseKind>) -> App {
        let settings = Settings {
            first_universe,
            ..Default::default()
        };
        let mut app = create_app(
            settings,
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window::default()),
                    exit_condition: ExitCondition::DontExit,
                    ..Default::default()
                })
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                        backends: None,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .set(AssetPlugin {
                    mode: AssetMode::Unprocessed,
                    ..Default::default()
                })
                .disable::<WinitPlugin>()
                .disable::<LogPlugin>(),
        )
        .unwrap();
        app.insert_resource(FallbackErrorHandler(panic_unless_window_is_required));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        app
    }

    #[rstest]
    #[case::random_universe(UniverseKind::Random { seed: Some(42) })]
    #[case::test_universe(UniverseKind::Test)]
    #[case::test_colonies(UniverseKind::TestColonies)]
    #[case::test_war(UniverseKind::TestWar)]
    fn the_game_runs(#[case] universe: UniverseKind) {
        let mut app = create_headless_app(Some(universe));
        app.init_resource::<DrawnUiFrames>();
        app.add_systems(
            EguiPrimaryContextPass,
            |mut frames: ResMut<DrawnUiFrames>| frames.0 += 1,
        );
        app.add_systems(
            PreUpdate,
            move_pointer
                .after(EguiPreUpdateSet::ProcessInput)
                .before(EguiPreUpdateSet::BeginPass),
        );
        // Otherwise, there might not be a single frame before some of these steps are done
        app.insert_resource(MinStepDuration(Duration::from_millis(100)));
        app.finish();
        app.cleanup();

        wait_until_in_game(&mut app);
        app.insert_resource(MinStepDuration::default());
        // A new game doesn't have any stations, so the only miner is done as soon as it's full
        let mut busy_ships = 0;
        for _ in 0..100 {
            app.update();
            let mut ships = app.world_mut().query_filtered::<&TaskQueue, With<Ship>>();
            let ships = ships.iter(app.world());
            busy_ships = busy_ships.max(ships.filter(|x| x.active_task().is_some()).count());
        }
        assert_eq!(&ApplicationState::InGame, application_state(&app));

        // Every kind of entity should be able to be displayed by the UI and gizmos
        let selectables: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<SelectableEntity>>()
            .iter(app.world())
            .collect();
        for entity in selectables.iter().step_by(selectables.len() / 40) {
            // Some of them might be gone by now, especially during a war
            let Ok(mut entity_mut) = app.world_mut().get_entity_mut(*entity) else {
                continue;
            };
            entity_mut.insert(EntityIsSelected {});
            app.update();
            if let Ok(mut entity) = app.world_mut().get_entity_mut(*entity) {
                entity.remove::<EntityIsSelected>();
            }
        }
        for entity in selectables {
            if let Ok(mut entity) = app.world_mut().get_entity_mut(entity) {
                entity.insert(EntityIsSelected {});
            }
        }
        app.world_mut()
            .resource_mut::<NextState<ConstructionMode>>()
            .set(ConstructionMode::On);
        for _ in 0..300 {
            app.update();
        }

        assert!(busy_ships > 0);
        assert!(app.world().resource::<DrawnUiFrames>().0 > 300);

        // Nothing but the UI is using these, so they'd disappear if it didn't keep them.
        let asset_server = app.world().resource::<AssetServer>();
        for icon in ["awaiting_signal", "buy", "idle", "move_to", "sell"] {
            let path = format!("sprites/task_icons/{icon}.svg");
            let image = asset_server.get_handle::<Image>(path);
            assert!(image.is_some_and(|x| asset_server.is_loaded(&x)), "{icon}");
        }

        assert!(find_ui_window(&mut app, "New Station").is_some());

        // Everything is selected, so there has to be a window which displays that.
        let ui_window = find_ui_window(&mut app, "Selection Icons and Counts").unwrap();
        assert_eq!(
            MouseCursorOverUiState::OverUI,
            hover(&mut app, ui_window.center())
        );
        assert_eq!(
            MouseCursorOverUiState::NotOverUI,
            hover(&mut app, ui_window.center_top() - egui::vec2(0.0, 50.0))
        );

        let test_name = match universe {
            UniverseKind::Random { .. } => "random",
            UniverseKind::Test => "test",
            UniverseKind::TestColonies => "colonies",
            UniverseKind::TestWar => "war",
        };
        save_and_load(&mut app, test_name);
    }

    /// That's what most players do, everyone else has started the game with some arguments.
    #[test]
    fn games_start_and_end_in_the_main_menu() {
        let mut app = create_headless_app(None);
        app.finish();
        app.cleanup();
        for seed in 1..=2 {
            for _ in 0..20 {
                app.update();
            }
            assert_eq!(&ApplicationState::Menu, application_state(&app));
            assert_eq!([0; 5], count_everything(&mut app));

            let mut settings = NewGameSettings {
                seed,
                ..Default::default()
            };
            // One more than usual, and a station on top of the planet
            settings.base.ships[0].1 += 1;
            settings.base.stations[0].1 += 1;
            settings.map.gate_cost = Percentage(42);
            let expected_map = settings.map.clone();
            app.world_mut().write_message(StartNewGameCommand(settings));
            app.update();
            wait_until_in_game(&mut app);
            for _ in 0..100 {
                app.update();
            }

            assert_eq!(&expected_map, app.world().resource::<MapSettings>());
            assert_eq!(
                &UniverseSeed::from_seed(seed),
                app.world().resource::<UniverseSeed>()
            );
            let [ships, stations, sectors, _, _] = count_everything(&mut app);
            assert_eq!([3 + 1, 2], [ships, stations]);
            // Everything else is hidden behind closed gates
            assert_eq!(1, sectors);

            // Something the player hasn't finished before they've left
            let mut mode = app
                .world_mut()
                .resource_mut::<NextState<ConstructionMode>>();
            mode.set(ConstructionMode::On);
            let ship = app
                .world_mut()
                .query_filtered::<Entity, With<Ship>>()
                .iter(app.world())
                .next();
            let mut ship = app.world_mut().entity_mut(ship.unwrap());
            ship.insert(EntityIsSelected {});
            let host = MultiplayerCommand::Host { port: 0 };
            app.world_mut().write_message(host);
            for _ in 0..5 {
                app.update();
            }
            let status = app.world().resource::<MultiplayerStatus>();
            assert!(matches!(status, MultiplayerStatus::Hosting { .. }));

            // Same as clicking on the button for that
            app.world_mut().write_message(MultiplayerCommand::Leave);
            let mut state = app.world_mut().resource_mut::<NextState<_>>();
            state.set(ApplicationState::Menu);
        }
    }

    fn application_state(app: &App) -> &ApplicationState {
        app.world().resource::<State<ApplicationState>>().get()
    }

    /// Everything is still selected and the construction mode is active, so there's a lot that could go wrong here.
    fn save_and_load(app: &mut App, test_name: &str) {
        let directory = std::env::temp_dir().join(format!(
            "rusty_space_game_{test_name}_{}",
            std::process::id()
        ));
        app.insert_resource(QuicksavePath(directory.join("quicksave.ron")));
        press_key(app, KeyCode::Escape);
        assert!(find_ui_window(app, "Game Menu").is_some());
        press_key(app, KeyCode::Escape);

        // Hovering over a sector which is going to be despawned
        app.world_mut()
            .query::<&mut Window>()
            .single_mut(app.world_mut())
            .unwrap()
            .set_cursor_position(Some(Vec2::new(500.0, 300.0)));

        press_key(app, KeyCode::F5);
        wait_for_save_file(app);
        let status = app.world().resource::<SaveFileStatus>();
        assert!(matches!(status, SaveFileStatus::Saved { .. }));
        let expected = count_everything(app);

        for _ in 0..50 {
            app.update();
        }

        for _ in 0..2 {
            press_key(app, KeyCode::F9);
            wait_for_save_file(app);
            let status = app.world().resource::<SaveFileStatus>();
            assert!(matches!(status, SaveFileStatus::Loaded));

            app.update();
            wait_until_in_game(app);
            assert_eq!(expected, count_everything(app));

            for _ in 0..100 {
                app.update();
            }
        }

        std::fs::remove_dir_all(directory).unwrap();
    }

    fn press_key(app: &mut App, key_code: KeyCode) {
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<Window>>()
            .single(app.world())
            .unwrap();
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window,
            });
            app.update();
        }
    }

    fn wait_until_in_game(app: &mut App) {
        let start = std::time::Instant::now();
        while application_state(app) != &ApplicationState::InGame {
            assert!(start.elapsed().as_secs() < 60);
            app.update();
        }
    }

    fn wait_for_save_file(app: &mut App) {
        let start = std::time::Instant::now();
        while app.world().resource::<SaveFileStatus>().is_busy() {
            assert!(start.elapsed().as_secs() < 60);
            app.update();
        }
    }

    /// The amount of ships, stations, sectors, gates and gate connections. None of them ever change on their own,
    /// as nobody is building any ships.
    fn count_everything(app: &mut App) -> [usize; 5] {
        fn count<T: Component>(app: &mut App) -> usize {
            let world = app.world_mut();
            world.query_filtered::<(), With<T>>().iter(world).count()
        }

        [
            count::<Ship>(app),
            count::<Station>(app),
            count::<Sector>(app),
            count::<Gate>(app),
            count::<GateConnection>(app),
        ]
    }

    fn find_ui_window(app: &mut App, name: &str) -> Option<egui::Rect> {
        app.world_mut()
            .query::<&mut EguiContext>()
            .single_mut(app.world_mut())
            .unwrap()
            .get_mut()
            .memory(|x| x.area_rect(egui::Id::new(Some(name))))
    }

    /// Moves the mouse to the given position within the UI.
    fn hover(app: &mut App, position: egui::Pos2) -> MouseCursorOverUiState {
        app.insert_resource(PointerPosition(position));
        for _ in 0..3 {
            app.update();
        }
        *app.world()
            .resource::<State<MouseCursorOverUiState>>()
            .get()
    }

    #[derive(Resource)]
    struct PointerPosition(egui::Pos2);

    fn move_pointer(position: Option<Res<PointerPosition>>, mut inputs: Query<&mut EguiInput>) {
        if let Some(position) = position {
            for mut input in &mut inputs {
                input.events.push(egui::Event::PointerMoved(position.0));
            }
        }
    }
}
