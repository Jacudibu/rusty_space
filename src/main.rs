use bevy::DefaultPlugins;
use bevy::app::Plugins;
use bevy::asset::AssetServer;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::{
    App, AppExit, Assets, Commands, Image, ImagePlugin, PluginGroup, Res, ResMut, Startup, Window,
    WindowPlugin, error,
};
use common::session_data;
use common::types::sprite_handles::SpriteHandles;
use game_data::{GameData, GameDataError, image_generator};
use settings::Settings;

mod construction_site_placement;
mod gizmos;
mod gui;
mod save_menu;
mod settings;
mod station_planner;
mod test_universe;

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

    let default_plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: get_window_title(&settings),
                ..Default::default()
            }),
            ..Default::default()
        })
        .set(ImagePlugin::default_nearest());

    match create_app(settings, default_plugins) {
        Ok(mut app) => app.run(),
        Err(error) => {
            error!("{error}");
            AppExit::error()
        }
    }
}

fn create_app<M>(
    settings: Settings,
    default_plugins: impl Plugins<M>,
) -> Result<App, GameDataError> {
    let mut app = App::new();
    if !cfg!(debug_assertions) {
        // By default, any error returned by a system and any panic within one crashes the game.
        // That's great to notice them during development, but players should be able to keep playing (and saving).
        app.set_error_handler(bevy::ecs::error::error);
    }

    app.add_plugins(default_plugins);

    GameData::load(
        &FileAssetReader::get_base_path().join("assets/data"),
        app.world_mut(),
    )?;
    app.insert_resource(settings);

    app.add_plugins((
        bevy_egui::EguiPlugin::default(),
        camera::CameraPlugin,
        construction_site_placement::ConstructionSitePlacementPlugin,
        common::CommonPlugin,
        entity_selection::plugin::EntitySelectionPlugin,
        gizmos::GizmoPlugin,
        gui::GUIPlugin,
        save_menu::SaveMenuPlugin,
        session_data::SessionDataPlugin,
        ship_ai::ShipAiPlugin,
        ship_user_controller::ShipControllerPlugin,
        simulation::plugin::SimulationPlugin,
        station_planner::StationPlannerPlugin,
        (
            test_universe::TestUniverseDataPlugin,
            universe_loader::UniverseLoadingPlugin,
            universe_saver::UniverseSaverPlugin,
        ),
        entity_spawners::plugin,
    ))
    .add_systems(Startup, initialize_data);

    Ok(app)
}

fn get_window_title(settings: &Settings) -> String {
    let config = if cfg!(debug_assertions) {
        "DEBUG"
    } else {
        "RELEASE"
    };

    format!("{} ships [{config}]", settings.total_ships())
}

pub fn initialize_data(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut image_assets: ResMut<Assets<Image>>,
) {
    let sprites = SpriteHandles {
        gate: asset_server.load("sprites/gate.png"),
        gate_selected: image_generator::generate_image_with_highlighted_corners_from_asset_path(
            "sprites/gate.png",
            &mut image_assets,
        ),
        planet: asset_server.load("sprites/planet.png"),
        planet_selected: image_generator::generate_image_with_highlighted_corners_from_asset_path(
            "sprites/planet.png",
            &mut image_assets,
        ),
        star: asset_server.load("sprites/star.png"),
        star_selected: image_generator::generate_image_with_highlighted_corners_from_asset_path(
            "sprites/star.png",
            &mut image_assets,
        ),
        station: asset_server.load("sprites/station.png"),
        station_selected: image_generator::generate_image_with_highlighted_corners_from_asset_path(
            "sprites/station.png",
            &mut image_assets,
        ),
        construction_site: asset_server.load("sprites/construction_site.png"),
        icon_unknown: asset_server.load("sprites/items/unknown.png"),
        icon_ship: asset_server.load("sprites/ships/ship_fighter.png"),
    };
    commands.insert_resource(sprites);
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::construction_site_placement::ConstructionMode;
    use crate::save_menu::QuicksavePath;
    use bevy::asset::AssetMode;
    use bevy::ecs::error::{BevyError, ErrorContext, FallbackErrorHandler};
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::log::LogPlugin;
    use bevy::prelude::{
        AssetPlugin, Component, Entity, IntoScheduleConfigs, KeyCode, NextState, PreUpdate, Query,
        Resource, State, Vec2, With,
    };
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{RenderCreation, WgpuSettings};
    use bevy::time::TimeUpdateStrategy;
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;
    use bevy_egui::{EguiContext, EguiInput, EguiPreUpdateSet, EguiPrimaryContextPass, egui};
    use common::components::task_queue::TaskQueue;
    use common::components::{Gate, GateConnection, Sector, SelectableEntity, Ship, Station};
    use common::states::{ApplicationState, MouseCursorOverUiState};
    use entity_selection::components::EntityIsSelected;
    use std::time::Duration;
    use universe_saver::SaveFileStatus;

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

    /// Runs the entire game without a window or a graphics card.
    #[test]
    fn the_game_runs() {
        let mut app = create_app(
            Settings::default(),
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
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        app.finish();
        app.cleanup();

        for _ in 0..100 {
            app.update();
        }
        assert_eq!(
            &ApplicationState::InGame,
            app.world().resource::<State<ApplicationState>>().get()
        );

        // Every kind of entity should be able to be displayed by the UI and gizmos
        let selectables: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<SelectableEntity>>()
            .iter(app.world())
            .collect();
        for entity in selectables.iter().step_by(selectables.len() / 40) {
            app.world_mut()
                .entity_mut(*entity)
                .insert(EntityIsSelected {});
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

        let busy_ships = app
            .world_mut()
            .query_filtered::<&TaskQueue, With<Ship>>()
            .iter(app.world())
            .filter(|x| x.active_task().is_some())
            .count();
        assert!(busy_ships > 0);
        assert!(app.world().resource::<DrawnUiFrames>().0 > 300);

        assert!(find_ui_window(&mut app, "Station Planner").is_some());

        // Everything is selected, so there has to be a window which displays that.
        let ui_window = find_ui_window(&mut app, "Selection Icons and Counts").unwrap();
        assert_eq!(
            MouseCursorOverUiState::OverUI,
            hover(&mut app, ui_window.center())
        );
        assert_eq!(
            MouseCursorOverUiState::NotOverUI,
            hover(&mut app, ui_window.right_top() + egui::vec2(50.0, -50.0))
        );

        save_and_load(&mut app);
    }

    /// Everything is still selected and the construction mode is active, so there's a lot that could go wrong here.
    fn save_and_load(app: &mut App) {
        let directory =
            std::env::temp_dir().join(format!("rusty_space_game_{}", std::process::id()));
        app.insert_resource(QuicksavePath(directory.join("quicksave.ron")));
        assert!(find_ui_window(app, "Save Menu").is_some());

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

            let mut updates = 0;
            loop {
                app.update();
                updates += 1;
                let state = app.world().resource::<State<ApplicationState>>();
                if updates > 1 && state.get() == &ApplicationState::InGame {
                    break;
                }
                assert!(updates < 1000);
            }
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
