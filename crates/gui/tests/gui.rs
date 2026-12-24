//! Looks at the text inside the windows and clicks on their buttons, all without having an actual window.

use bevy::asset::{AssetApp, AssetPlugin};
use bevy::gizmos::GizmoAsset;
use bevy::image::Image;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputPlugin};
use bevy::mesh::Mesh;
use bevy::prelude::{
    App, Color, Entity, IntoScheduleConfigs, KeyCode, Last, MessageReader, Name, NextState,
    PostUpdate, Query, ResMut, Resource, State, Vec2, Window,
};
use bevy::shader::Shader;
use bevy::window::{WindowPlugin, WindowResolution};
use bevy_egui::{EguiFullOutput, EguiInput, EguiPostUpdateSet, egui};
use common::commands::BuildOrderChange;
use common::components::task_queue::TaskQueue;
use common::components::{Faction, LocalPlayerFaction, Ship, Station};
use common::session_data::ship_configs::{
    MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipConfigurationAddedEvent,
};
use common::types::entity_id_map::FactionIdMap;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use game_data::{ConstructableModuleId, STORAGE_MODULE_ID};
use graphics::GraphicsPlugin;
use gui::GuiPlugin;
use persistence::data::ShipBehaviorSaveData;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use player_input::{ConstructionMode, EntityIsSelected, PlannedStation, PlayerInputPlugin};
use std::path::PathBuf;
use std::time::Duration;
use test_utils::helpers::*;
use test_utils::test_app::TestApp;
use universe_loader::{LoadingBudget, LoadingState, load_universe};
use universe_saver::{UniverseSaverPlugin, create_snapshot};

/// All text that's visible right now, and where it is.
#[derive(Resource, Default)]
struct VisibleText(Vec<(String, egui::Rect)>);

fn read_visible_text(outputs: Query<&EguiFullOutput>, mut result: ResMut<VisibleText>) {
    fn read(shape: &egui::Shape, result: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|x| read(x, result)),
            egui::Shape::Text(text) => {
                result.push((text.galley.text().to_string(), text.visual_bounding_rect()));
            }
            _ => {}
        }
    }

    result.0.clear();
    for output in outputs.iter().filter_map(|x| x.0.as_ref()) {
        for shape in &output.shapes {
            read(&shape.shape, &mut result.0);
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
            app.add_plugins((
                GraphicsPlugin { asset_directory },
                PlayerInputPlugin,
                UniverseSaverPlugin,
                GuiPlugin,
            ));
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
            app.add_systems(
                PostUpdate,
                read_visible_text
                    .after(EguiPostUpdateSet::EndPass)
                    .before(EguiPostUpdateSet::ProcessOutput),
            );
        });
    app.sectors.add(LEFT_SECTOR);
    for (name, y, faction) in [("Our", 100.0, player), ("Their", -100.0, someone_else)] {
        app.stations
            .add(left(0.0, y), format!("{name} Station"), faction)
            .with_basic_modules();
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

fn click(app: &mut App, text: &str) {
    let visible_text = app.world().resource::<VisibleText>();
    let position = visible_text
        .0
        .iter()
        .find(|(x, _)| x == text)
        .map(|(_, rect)| rect.center())
        .unwrap_or_else(|| panic!("{text} isn't visible: {:#?}", self::visible_text(app)));

    let button = |pressed| egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for event in [
        egui::Event::PointerMoved(position),
        button(true),
        button(false),
    ] {
        app.world_mut()
            .query::<&mut EguiInput>()
            .single_mut(app.world_mut())
            .unwrap()
            .events
            .push(event);
        app.update();
    }
    // Some things need a moment to unfold
    run_ticks(app, 5);
}

/// Returns everything the player wanted to do since the last time this was called.
fn take_commands(app: &mut App) -> Vec<PlayerCommand> {
    std::mem::take(&mut app.world_mut().resource_mut::<SentCommands>().0)
}

#[test]
fn nothing_is_displayed_without_a_reason() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    assert_eq!(vec!["Save (F5)", "Load (F9)"], visible_text(&app));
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
fn new_stations_can_be_planned() {
    let mut app = create_app();
    let planned = |app: &App| app.world().resource::<PlannedStation>().build_order.clone();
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
}

/// V is also the shortcut to leave the construction mode.
#[test]
fn shortcuts_are_ignored_while_typing() {
    let mut app = create_app();
    app.world_mut()
        .resource_mut::<NextState<ConstructionMode>>()
        .set(ConstructionMode::On);
    run_ticks(&mut app, 5);

    let press_v = |app: &mut App| {
        let window = single::<Window>(app);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyV,
                logical_key: Key::Character("v".into()),
                text: Some("v".into()),
                repeat: false,
                state,
                window,
            });
            run_ticks(app, 2);
        }
    };

    click(&mut app, "Fancy Station");
    press_v(&mut app);
    let name = app.world().resource::<PlannedStation>().name();
    assert_eq!("Fancy Station".len() + 1, name.len(), "{name}");
    assert!(is_visible(&app, "New Station"));

    // Clicking on something else ends the input
    click(&mut app, "New Station");
    press_v(&mut app);
    assert!(!is_visible(&app, "New Station"));
}
