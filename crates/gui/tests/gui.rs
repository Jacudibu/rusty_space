//! Looks at the text inside the windows and clicks on their buttons, all without having an actual window.

use bevy::asset::{AssetApp, AssetPlugin};
use bevy::diagnostic::FrameCountPlugin;
use bevy::gizmos::GizmoAsset;
use bevy::image::Image;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputPlugin};
use bevy::mesh::Mesh;
use bevy::prelude::{
    App, Color, Entity, IntoScheduleConfigs, KeyCode, Last, MessageReader, Name, NextState,
    PostUpdate, Query, ResMut, Resource, State, Time, Vec2, Virtual, Window,
};
use bevy::shader::Shader;
use bevy::time::{Fixed, TimeUpdateStrategy};
use bevy::window::{WindowPlugin, WindowResolution};
use bevy_egui::{EguiFullOutput, EguiInput, EguiPostUpdateSet, egui};
use common::commands::BuildOrderChange;
use common::components::task_queue::TaskQueue;
use common::components::{ConstructionSite, Faction, LocalPlayerFaction, Ship, Station};
use common::constants;
use common::session_data::ship_configs::{
    MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipConfigurationAddedEvent,
};
use common::states::{MouseCursorOverUiState, SimulationState};
use common::types::entity_id_map::FactionIdMap;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use game_data::{ConstructableModuleId, STORAGE_MODULE_ID};
use graphics::{GraphicsPlugin, SpriteHandles};
use gui::GuiPlugin;
use persistence::data::ShipBehaviorSaveData;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use player_input::{ConstructionMode, EntityIsSelected, PlannedStation, PlayerInputPlugin};
use std::path::PathBuf;
use std::time::Duration;
use test_utils::helpers::*;
use test_utils::test_app::TestApp;
use universe_loader::{LoadingBudget, LoadingState, MinStepDuration, load_universe};
use universe_saver::{UniverseSaverPlugin, create_snapshot};

/// Every update takes 100 milliseconds in here.
const FRAME_RATE: &str = "FPS: 10 (~100.0ms, 100ms max)";

/// All text that's visible right now, and where it is.
#[derive(Resource, Default)]
struct VisibleText(Vec<(String, egui::Rect)>);

/// The positions of all bubbles in the background of the loading screen.
#[derive(Resource, Default)]
struct VisibleBubbles(Vec<egui::Pos2>);

fn read_visible_shapes(
    outputs: Query<&EguiFullOutput>,
    mut texts: ResMut<VisibleText>,
    mut bubbles: ResMut<VisibleBubbles>,
) {
    fn read(shape: &egui::Shape, texts: &mut VisibleText, bubbles: &mut VisibleBubbles) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|x| read(x, texts, bubbles)),
            egui::Shape::Text(text) => {
                let rect = text.visual_bounding_rect();
                texts.0.push((text.galley.text().to_string(), rect));
            }
            egui::Shape::Path(path) if path.points.len() == 6 => {
                bubbles.0.push(path.visual_bounding_rect().center());
            }
            _ => {}
        }
    }

    texts.0.clear();
    bubbles.0.clear();
    for output in outputs.iter().filter_map(|x| x.0.as_ref()) {
        for shape in &output.shapes {
            read(&shape.shape, &mut texts, &mut bubbles);
        }
    }
}

#[derive(Resource, Default)]
struct SentCommands(Vec<PlayerCommand>);

fn remember_commands(
    mut commands: MessageReader<IssuedPlayerCommand>,
    mut result: ResMut<SentCommands>,
) {
    result.0.extend(commands.read().map(|x| x.command.clone()));
}

/// There's a station and a ship called "Our ...", and the same thing for somebody else.
fn create_app() -> App {
    create_app_with_build_order(vec![])
}

/// Our own station is going to be expanded with these modules.
fn create_app_with_build_order(build_order: Vec<ConstructableModuleId>) -> App {
    let [player, someone_else] = [PersistentFactionId::next(), PersistentFactionId::next()];
    let mut app = TestApp::default()
        .with_one_tick_per_update()
        .with_setup(move |app| {
            let asset_directory =
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
            app.add_plugins((
                AssetPlugin {
                    file_path: asset_directory.to_string_lossy().into(),
                    ..Default::default()
                },
                FrameCountPlugin,
                InputPlugin,
                WindowPlugin {
                    primary_window: Some(Window {
                        resolution: WindowResolution::new(1600, 1200),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ));
            app.init_asset::<Image>()
                .init_asset::<Mesh>()
                .init_asset::<Shader>()
                .init_asset::<GizmoAsset>();
            SpriteHandles::load(&asset_directory, app).unwrap();
            app.add_plugins((
                GraphicsPlugin,
                PlayerInputPlugin,
                UniverseSaverPlugin,
                GuiPlugin,
            ));
            app.insert_resource(Time::<Fixed>::from_hz(constants::TICKS_PER_SECOND));
            app.add_message::<IssuedPlayerCommand>();
            app.insert_resource(LocalPlayerFaction { faction_id: player });
            for faction_id in [player, someone_else] {
                let faction = app.world_mut().spawn((
                    Name::new("Some faction"),
                    Faction {
                        faction_id,
                        players: Vec::new(),
                        faction_color: Color::WHITE,
                    },
                ));
                let faction = faction.id().into();
                app.world_mut()
                    .resource_mut::<FactionIdMap>()
                    .insert(faction_id, faction);
            }
            app.add_message::<ShipConfigurationAddedEvent>();
            app.world_mut().write_message(ShipConfigurationAddedEvent {
                id: MOCK_TRANSPORT_SHIP_CONFIG_ID,
            });

            app.init_resource::<SentCommands>();
            app.add_systems(Last, remember_commands);
            app.init_resource::<VisibleText>();
            app.init_resource::<VisibleBubbles>();
            app.add_systems(
                PostUpdate,
                read_visible_shapes
                    .after(EguiPostUpdateSet::EndPass)
                    .before(EguiPostUpdateSet::ProcessOutput),
            );
        });
    app.sectors.add(LEFT_SECTOR);
    for (name, y, faction) in [("Our", 100.0, player), ("Their", -100.0, someone_else)] {
        let station = app
            .stations
            .add(left(0.0, y), format!("{name} Station"), faction)
            .with_basic_modules();
        if faction == player && !build_order.is_empty() {
            station.with_construction_site(build_order.clone(), 0.0);
        }
        app.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(100.0, y),
            0.0,
            format!("{name} Ship"),
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
    }
    app.build()
}

fn select(app: &mut App, name: &str) -> Entity {
    let entity = find_by_name(app, name);
    app.world_mut()
        .entity_mut(entity)
        .insert(EntityIsSelected {});
    run_ticks(app, 5);
    entity
}

fn visible_text(app: &App) -> Vec<&str> {
    let text = app.world().resource::<VisibleText>();
    text.0.iter().map(|(text, _)| text.as_str()).collect()
}

fn is_visible(app: &App, text: &str) -> bool {
    visible_text(app).iter().any(|x| x.contains(text))
}

fn find_text(app: &App, text: &str) -> egui::Rect {
    let visible_text = app.world().resource::<VisibleText>();
    visible_text
        .0
        .iter()
        .find(|(x, _)| x == text)
        .map(|(_, rect)| *rect)
        .unwrap_or_else(|| panic!("{text} isn't visible: {:#?}", self::visible_text(app)))
}

fn click(app: &mut App, text: &str) {
    let position = find_text(app, text).center();
    send_event(app, egui::Event::PointerMoved(position));
    app.update();
    press_mouse_button(app, position, true);
    press_mouse_button(app, position, false);
    // Some things need a moment to unfold
    run_ticks(app, 5);
}

fn press_mouse_button(app: &mut App, position: egui::Pos2, pressed: bool) {
    send_event(
        app,
        egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        },
    );
    app.update();
}

fn send_event(app: &mut App, event: egui::Event) {
    app.world_mut()
        .query::<&mut EguiInput>()
        .single_mut(app.world_mut())
        .unwrap()
        .events
        .push(event);
}

fn press_key(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let window = single::<Window>(app);
    let text = match &logical_key {
        Key::Character(text) => Some(text.clone()),
        _ => None,
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            text: text.clone(),
            repeat: false,
            state,
            window,
        });
        run_ticks(app, 2);
    }
}

/// Returns everything the player wanted to do since the last time this was called.
fn take_commands(app: &mut App) -> Vec<PlayerCommand> {
    std::mem::take(&mut app.world_mut().resource_mut::<SentCommands>().0)
}

#[test]
fn nothing_is_displayed_without_a_reason() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let performance = [FRAME_RATE, "Sim: ..."];
    let save_menu = ["Save (F5)", "Load (F9)"];
    assert_eq!([performance, save_menu].concat(), visible_text(&app));
}

#[test]
fn simulation_speed_is_measured_unless_it_is_paused() {
    let mut app = create_app();
    run_ticks(&mut app, 20);
    let text = visible_text(&app)[1];
    assert!(text.starts_with("Sim: 10 (~"), "{text}");

    let mut set_paused = |is_paused, ticks| {
        app.world_mut()
            .resource_mut::<NextState<SimulationState>>()
            .set(if is_paused {
                SimulationState::Paused
            } else {
                SimulationState::Running
            });
        run_ticks(&mut app, ticks);
        visible_text(&app)[1].to_string()
    };
    assert_eq!("Sim: paused", set_paused(true, 20));
    // The break doesn't count as a slow tick
    assert_eq!("Sim: ...", set_paused(false, 5));
    assert!(set_paused(false, 15).starts_with("Sim: 10 (~"));
}

#[test]
fn frame_rate_is_updated_while_the_game_is_paused() {
    let mut app = create_app();
    app.world_mut().resource_mut::<Time<Virtual>>().pause();

    let mut update = |milliseconds, times| {
        let duration = Duration::from_millis(milliseconds);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(duration));
        run_ticks(&mut app, times);
        visible_text(&app)[0].to_string()
    };
    assert_eq!("FPS: 50 (~20.0ms, 20ms max)", update(20, 150));

    // A single slow frame doesn't change the average that much
    update(140, 1);
    assert_eq!("FPS: 48 (~21.0ms, 140ms max)", update(20, 20));
}

#[test]
fn performance_does_not_block_the_mouse() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let mut is_mouse_over_ui = |text: &str| {
        let position = find_text(&app, text).center();
        send_event(&mut app, egui::Event::PointerMoved(position));
        run_ticks(&mut app, 3);
        let state = app.world().resource::<State<MouseCursorOverUiState>>();
        state.get() == &MouseCursorOverUiState::OverUI
    };
    assert!(is_mouse_over_ui("Save (F5)"));
    assert!(!is_mouse_over_ui(FRAME_RATE));
}

#[test]
fn performance_can_be_hidden() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    for is_visible in [true, false, true] {
        assert_eq!(is_visible, self::is_visible(&app, "FPS"));
        press_key(&mut app, KeyCode::F1, Key::F1);
    }
}

#[test]
fn loading_screen_is_visible_until_everything_is_loaded() {
    let mut app = create_app();
    let data = create_snapshot(app.world_mut());
    // Loads a single thing per frame
    app.insert_resource(LoadingBudget(Duration::ZERO));
    load_universe(app.world_mut(), data);

    let mut progress = Vec::new();
    app.update();
    while app.world().contains_resource::<State<LoadingState>>() {
        assert!(is_visible(&app, "Rusty Space"));
        assert!(!is_visible(&app, "Save (F5)"));
        let percentage = visible_text(&app)
            .iter()
            .find_map(|x| x.strip_suffix('%'))
            .map(|x| x.parse::<u32>().unwrap());
        progress.push(percentage.unwrap());
        app.update();
    }
    progress.dedup();
    // A sector, two stations and two ships
    assert_eq!(vec![0, 20, 40, 60, 80, 100], progress);

    assert!(!is_visible(&app, "Rusty Space"));
    assert!(is_visible(&app, "Save (F5)"));
}

#[test]
fn background_of_the_loading_screen_moves_with_the_mouse() {
    let mut app = create_app();
    let data = create_snapshot(app.world_mut());
    app.insert_resource(MinStepDuration(Duration::MAX));
    load_universe(app.world_mut(), data);
    app.update();

    let bubble_after_a_while = |app: &mut App| {
        for _ in 0..30 {
            app.update();
        }
        app.world().resource::<VisibleBubbles>().0[0]
    };
    let without_mouse = bubble_after_a_while(&mut app);

    let top_right = egui::pos2(100_000.0, -100_000.0);
    send_event(&mut app, egui::Event::PointerMoved(top_right));
    let mouse_at_the_top_right = bubble_after_a_while(&mut app);
    assert!(mouse_at_the_top_right.x < without_mouse.x - 10.0);
    assert!(mouse_at_the_top_right.y > without_mouse.y + 10.0);

    // The mouse left the window
    send_event(&mut app, egui::Event::PointerGone);
    let without_mouse_again = bubble_after_a_while(&mut app);
    assert!(without_mouse.distance(without_mouse_again) < 0.1);
}

#[test]
fn everything_that_is_selected_gets_listed() {
    let mut app = create_app();
    select(&mut app, "Our Ship");
    assert!(is_visible(&app, "Our Ship"));
    assert!(is_visible(&app, "Stats"));

    // There's not enough space for the details of more than one thing
    select(&mut app, "Their Ship");
    select(&mut app, "Our Station");
    for text in ["Our Ship", "Their Ship", "Our Station", "x 2", "x 1"] {
        assert!(is_visible(&app, text), "{text}");
    }
    assert!(!is_visible(&app, "Stats"));
}

#[test]
fn tasks_of_our_own_ships_can_be_cancelled() {
    let mut app = create_app();
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let select_busy_ship = |app: &mut App, name| {
        let ship = select(app, name);
        let tasks = [1.0, 2.0, 3.0].map(|x| move_to(sector, Vec2::new(x, 0.0)).into());
        enqueue(app, ship, tasks);
        app.world_mut()
            .get_mut::<TaskQueue>(ship)
            .unwrap()
            .advance();
        run_ticks(app, 5);
        for task in ["Move to [1,0]", "Move to [2,0]", "Move to [3,0]"] {
            assert!(is_visible(app, task));
        }
        ship
    };

    let ship = select_busy_ship(&mut app, "Our Ship");
    // The first one belongs to the active task
    click(&mut app, "x");
    let expected = PlayerCommand::CancelTask {
        ship: get::<Ship>(&app, ship).id(),
        task: task_id(&app, ship, 0).unwrap(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    app.world_mut()
        .entity_mut(ship)
        .remove::<EntityIsSelected>();

    select_busy_ship(&mut app, "Their Ship");
    assert!(!visible_text(&app).contains(&"x"));
    assert!(!is_visible(&app, "Self-Destruct"));
}

#[test]
fn our_own_stations_can_be_expanded() {
    let mut app = create_app();
    let station = select(&mut app, "Our Station");
    assert!(is_visible(&app, "Docking Bay (0/"));
    assert!(is_visible(&app, "Inventory"));

    click(&mut app, "Expand Station");
    click(&mut app, "+ Storage");
    let expected = PlayerCommand::ChangeBuildOrder {
        station: get::<Station>(&app, station).id,
        change: BuildOrderChange::Add(ConstructableModuleId::StorageModule(STORAGE_MODULE_ID)),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    app.world_mut()
        .entity_mut(station)
        .remove::<EntityIsSelected>();

    select(&mut app, "Their Station");
    assert!(is_visible(&app, "Inventory"));
    assert!(!is_visible(&app, "Expand Station"));
}

#[test]
fn build_orders_can_be_changed() {
    let module = ConstructableModuleId::StorageModule(STORAGE_MODULE_ID);
    let mut app = create_app_with_build_order(vec![module; 3]);
    let station = select(&mut app, "Our Station");
    let construction_site = get::<Station>(&app, station).construction_site.unwrap();
    let build_order = |app: &App| {
        let site = get::<ConstructionSite>(app, construction_site.into());
        site.build_order.clone()
    };
    let expected = |app: &App, change: BuildOrderChange| {
        vec![PlayerCommand::ChangeBuildOrder {
            station: get::<Station>(app, station).id,
            change,
        }]
    };
    click(&mut app, "Expand Station");

    // Only the first arrow is disabled, and it doesn't do anything
    click(&mut app, "⬆");
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "x");
    let first = build_order(&app)[0].id;
    let expected_commands = expected(&app, BuildOrderChange::Remove(first));
    assert_eq!(expected_commands, take_commands(&mut app));

    // The order changes while the mouse button is still held down, so there's another module at the same position
    let position = find_text(&app, "x").center();
    press_mouse_button(&mut app, position, true);
    app.world_mut()
        .get_mut::<ConstructionSite>(construction_site.into())
        .unwrap()
        .build_order
        .rotate_left(1);
    run_ticks(&mut app, 2);
    assert_eq!(position, find_text(&app, "x").center());
    press_mouse_button(&mut app, position, false);
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "x");
    let expected_commands = expected(&app, BuildOrderChange::Remove(build_order(&app)[0].id));
    assert_eq!(expected_commands, take_commands(&mut app));
}

#[test]
fn new_stations_can_be_planned() {
    let mut app = create_app();
    let planned = |app: &App| -> Vec<_> {
        let planned_station = app.world().resource::<PlannedStation>();
        planned_station.modules().collect()
    };
    let mut expected = planned(&app);

    app.world_mut()
        .resource_mut::<NextState<ConstructionMode>>()
        .set(ConstructionMode::On);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "New Station"));

    click(&mut app, "+ Storage");
    expected.push(ConstructableModuleId::StorageModule(STORAGE_MODULE_ID));
    assert_eq!(expected, planned(&app));

    click(&mut app, "x");
    expected.remove(0);
    assert_eq!(expected, planned(&app));

    click(&mut app, "⬆");
    assert_eq!(expected, planned(&app), "The first one can't be moved");
    click(&mut app, "+ Storage");
    click(&mut app, "x");
    expected.remove(0);
    expected.push(ConstructableModuleId::StorageModule(STORAGE_MODULE_ID));
    assert_eq!(expected, planned(&app));
}

/// V is also the shortcut to leave the construction mode.
#[test]
fn shortcuts_are_ignored_while_typing() {
    let mut app = create_app();
    app.world_mut()
        .resource_mut::<NextState<ConstructionMode>>()
        .set(ConstructionMode::On);
    run_ticks(&mut app, 5);

    click(&mut app, "Fancy Station");
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    let name = app.world().resource::<PlannedStation>().name();
    assert_eq!("Fancy Station".len() + 1, name.len(), "{name}");
    assert!(is_visible(&app, "New Station"));

    // Clicking on something else ends the input
    click(&mut app, "New Station");
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    assert!(!is_visible(&app, "New Station"));
}
