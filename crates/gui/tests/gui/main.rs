//! Looks at the text inside the windows and clicks on their buttons, all without having an actual window.

use bevy::asset::{AssetApp, AssetPlugin};
use bevy::diagnostic::FrameCountPlugin;
use bevy::ecs::system::SystemState;
use bevy::gizmos::GizmoAsset;
use bevy::image::Image;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::mesh::Mesh;
use bevy::prelude::{
    App, AppExit, Color, Entity, GlobalTransform, InheritedVisibility, IntoScheduleConfigs,
    KeyCode, Message, MessageReader, MouseButton, Mut, Name, NextState, PostUpdate, Query, ResMut,
    Resource, State, Time, Transform, Vec2, Virtual, Window, With,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::Shader;
use bevy::sprite_render::ColorMaterial;
use bevy::time::{Fixed, TimeUpdateStrategy};
use bevy::window::{WindowPlugin, WindowResolution};
use bevy_egui::{EguiFullOutput, EguiInput, EguiPostUpdateSet, egui};
use common::commands::ShipOrderChange;
use common::components::shipyard::Shipyard;
use common::components::task_queue::TaskQueue;
use common::components::{
    AsteroidMiner, ClosedGate, Faction, Gate, Generator, Health, IconImage, IconPicture, IconSign,
    IsDocked, LocalPlayerFaction, Owner, Retreat, Sector, SectorWithAsteroids, Ship, ShipIcon,
    Station, StationIcon, SubIcon, TractorBeam, UnexploredGate, Wreck,
};
use common::constants;
use common::events::StationWasPlacedEvent;
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::simulation_time::SimulationTimestamp;
use common::states::{ApplicationState, MouseCursorOverUiState, SimulationState};
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::entity_id_map::FactionIdMap;
use common::types::entity_wrappers::TypedEntity;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId, PersistentGateId,
    PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_role::ShipRole;
use common::types::ship_tasks::Follow;
use common::types::station_repairs::StationRepairs;
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};
use economy::{Inventory, TradeIntent};
use game_data::{
    COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, ConstructableModules,
    DOCKING_MODULE_T0_ID, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID, ItemId, ItemManifest, ModuleKind,
    PlanetBuildingId, ProductionModuleId, RECYCLING_MODULE_T1_ID, REFINED_METALS_ITEM_ID, RecipeId,
    SHIPYARD_MODULE_T0_ID, SILICA_ITEM_ID, STORAGE_MODULE_T0_ID, WAFER_ITEM_ID,
};
use graphics::{GraphicsPlugin, SpriteHandles};
use gui::{GuiPlugin, PlayerNamePath, QuicksavePath};
use hexx::Hex;
use map_generation::{CurrentMap, SectorKind};
use multiplayer::{MultiplayerCommand, MultiplayerStatus};
use navigation::DistancesPlugin;
use new_game::StartNewGameCommand;
use persistence::data::{
    CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData, UnexploredGateSaveData,
};
use player_commands::{
    CommandOutbox, CommandQueuePlugin, IssuedPlayerCommand, PendingCommands, PlayerCommand,
};
use player_input::{
    BuildingPicker, ConstructionMode, EntityIsSelected, MainCamera, MouseCursor,
    MouseSectorPosition, PlayerInputPlugin,
};
use rstest::rstest;
use save_games::{
    LoadingBudget, LoadingState, MinStepDuration, SaveFileCommand, create_snapshot, load_universe,
};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::Duration;
use test_utils::helpers::*;
use test_utils::test_app::{FIGHTER_SHIP_CONFIG_ID, TestApp, WRECK_PARTS, use_mock_ship_templates};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::gate_builder::closed_gate;
use universe_builder::station_builder::IndividualStationBuilder;

mod button_bar;
mod closed_gates;
mod colonies;
mod context_menu;
mod entity_list;
mod evil_gates;
mod fleets;
mod game_menu;
mod generator_upgrades;
mod main_menu;
mod multiplayer_menu;
mod new_game_menu;
mod overview;
mod sections;
mod selection_menu;
mod ship_templates;
mod supply_and_demand;
mod workforce;

/// Every update takes 100 milliseconds in here.
const FRAME_RATE: &str = "FPS: 10 (~100.0ms, 100ms max)";

/// All of them share the same name.
const GENERATOR: &str = "Ancient Generator";
const SUPPLY_BOX: &str = "Supplied by our traders";

const BUILDER: ShipTemplateId = MOCK_CONSTRUCTION_SHIP_CONFIG_ID.id;
const HARVESTER: ShipTemplateId = MOCK_HARVESTING_SHIP_CONFIG_ID.id;
const MINER: ShipTemplateId = MOCK_MINING_SHIP_CONFIG_ID.id;
const TRANSPORTER: ShipTemplateId = MOCK_TRANSPORT_SHIP_CONFIG_ID.id;

/// All text that's visible right now, and where it is.
#[derive(Resource, Default)]
struct VisibleText(Vec<(String, egui::Rect)>);

/// The positions of all bubbles in the background of the loading screen.
#[derive(Resource, Default)]
struct VisibleBubbles(Vec<egui::Pos2>);

/// What would be inside of the clipboard now.
#[derive(Resource, Default)]
struct CopiedText(Option<String>);

fn remember_copied_text(outputs: Query<&EguiFullOutput>, mut copied: ResMut<CopiedText>) {
    for output in outputs.iter().filter_map(|x| x.0.as_ref()) {
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                copied.0 = Some(text.clone());
            }
        }
    }
}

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

/// Everything of that kind the player has asked for.
#[derive(Resource)]
struct Sent<T>(Vec<T>);

fn remember_sent<T: Message + Clone>(mut messages: MessageReader<T>, mut result: ResMut<Sent<T>>) {
    result.0.extend(messages.read().cloned());
}

/// Returns everything since the last time this was called.
fn take_sent<T: Message>(app: &mut App) -> Vec<T> {
    std::mem::take(&mut app.world_mut().resource_mut::<Sent<T>>().0)
}

/// There's a station and a ship called "Our ...", and the same thing for somebody else.
fn create_app() -> App {
    create_app_with(|_| {}, |_, _| {})
}

/// Same as [create_app], but with other stations, and more things in the universe. Some of those might belong to us.
fn create_app_with(
    change_station: impl Fn(&mut IndividualStationBuilder),
    add_more: impl FnOnce(&mut TestApp, PersistentFactionId),
) -> App {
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
                .init_asset::<GizmoAsset>()
                .init_asset::<ColorMaterial>()
                .init_asset::<ShaderBuffer>()
                .init_resource::<bevy::camera::ClearColor>();
            // Nobody is going to see them
            SpriteHandles::load_with_resolution(&asset_directory, app, 1.0).unwrap();
            app.add_plugins((GraphicsPlugin, PlayerInputPlugin, GuiPlugin));
            app.add_plugins(DistancesPlugin);
            app.insert_resource(Time::<Fixed>::from_hz(constants::TICKS_PER_SECOND));
            app.add_plugins(CommandQueuePlugin);
            // Nobody executes these in here
            app.add_message::<MultiplayerCommand>();
            app.add_message::<StartNewGameCommand>();
            app.insert_resource(MultiplayerStatus::Offline(None));
            let nowhere = std::env::temp_dir().join("rusty_space_does_not_exist/player_name.txt");
            app.insert_resource(QuicksavePath(nowhere.with_file_name("quicksave.ron")));
            app.insert_resource(PlayerNamePath(nowhere));
            app.insert_resource(LocalPlayerFaction { faction_id: player });
            use_mock_ship_templates(app, player);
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
            app.insert_resource(Sent::<IssuedPlayerCommand>(Vec::new()));
            app.insert_resource(Sent::<MultiplayerCommand>(Vec::new()));
            app.insert_resource(Sent::<SaveFileCommand>(Vec::new()));
            app.insert_resource(Sent::<StartNewGameCommand>(Vec::new()));
            app.insert_resource(Sent::<AppExit>(Vec::new()));
            app.add_systems(
                PostUpdate,
                (
                    remember_sent::<IssuedPlayerCommand>,
                    remember_sent::<MultiplayerCommand>,
                    remember_sent::<SaveFileCommand>,
                    remember_sent::<StartNewGameCommand>,
                    remember_sent::<AppExit>,
                )
                    .after(EguiPostUpdateSet::EndPass),
            );
            app.init_resource::<VisibleText>();
            app.init_resource::<VisibleBubbles>();
            app.init_resource::<CopiedText>();
            app.add_systems(
                PostUpdate,
                (read_visible_shapes, remember_copied_text)
                    .after(EguiPostUpdateSet::EndPass)
                    .before(EguiPostUpdateSet::ProcessOutput),
            );
        });
    app.sectors
        .add(LEFT_SECTOR)
        .with_owner(player)
        .with_energy_cells(100)
        .with_generator_at(Vec2::new(-200.0, 0.0));
    for (name, y, faction) in [("Our", 100.0, player), ("Their", -100.0, someone_else)] {
        let station = app
            .stations
            .add(left(0.0, y), format!("{name} Station"), faction)
            .with_basic_modules();
        change_station(station);
        app.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(100.0, y),
            0.0,
            format!("{name} Ship"),
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
    }
    add_more(&mut app, player);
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

fn deselect(app: &mut App, entity: Entity) {
    app.world_mut()
        .entity_mut(entity)
        .remove::<EntityIsSelected>();
    run_ticks(app, 5);
}

fn set_paused(app: &mut App, is_paused: bool) {
    let state = if is_paused {
        SimulationState::Paused
    } else {
        SimulationState::Running
    };
    app.world_mut()
        .resource_mut::<NextState<SimulationState>>()
        .set(state);
}

fn visible_text(app: &App) -> Vec<&str> {
    let text = app.world().resource::<VisibleText>();
    text.0.iter().map(|(text, _)| text.as_str()).collect()
}

/// The button in the upper right corner
const CLOSE: &str = "❌";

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

/// The positions of every single one, starting at the top.
fn find_all(app: &App, text: &str) -> Vec<egui::Rect> {
    let visible_text = app.world().resource::<VisibleText>();
    let mut result: Vec<_> = visible_text
        .0
        .iter()
        .filter(|(x, _)| x == text)
        .map(|(_, rect)| *rect)
        .collect();
    result.sort_by(|a, b| a.top().total_cmp(&b.top()));
    result
}

fn click(app: &mut App, text: &str) {
    let position = find_text(app, text).center();
    click_at(app, position);
}

fn click_at(app: &mut App, position: egui::Pos2) {
    move_mouse(app, position);
    press_mouse_button(app, position, true);
    press_mouse_button(app, position, false);
    // Some things need a moment to unfold
    run_ticks(app, 5);
}

fn scroll(app: &mut App, position: egui::Pos2, distance: f32) {
    move_mouse(app, position);
    let event = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -distance),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
    };
    send_event(app, event);
    // It takes a moment, because scrolling is animated
    run_ticks(app, 20);
}

/// Chooses something from the list of all modules, which is too long to show all of it at once.
fn add_module(app: &mut App, name: &str) {
    click(app, "+ Add Module");
    if find_all(app, name).is_empty() {
        let position = find_text(app, "Meal Production").center();
        scroll(app, position, 1e6);
    }
    click(app, name);
}

fn move_mouse(app: &mut App, position: egui::Pos2) {
    send_event(app, egui::Event::PointerMoved(position));
    app.update();
}

fn right_click_at(app: &mut App, position: egui::Pos2) {
    move_mouse(app, position);
    for pressed in [true, false] {
        change_mouse_button(app, position, egui::PointerButton::Secondary, pressed);
    }
    run_ticks(app, 5);
}

fn press_mouse_button(app: &mut App, position: egui::Pos2, pressed: bool) {
    change_mouse_button(app, position, egui::PointerButton::Primary, pressed);
}

fn change_mouse_button(
    app: &mut App,
    position: egui::Pos2,
    button: egui::PointerButton,
    pressed: bool,
) {
    send_event(
        app,
        egui::Event::PointerButton {
            pos: position,
            button,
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
    for state in [ButtonState::Pressed, ButtonState::Released] {
        change_key(app, key_code, logical_key.clone(), state);
    }
}

fn change_key(app: &mut App, key_code: KeyCode, logical_key: Key, state: ButtonState) {
    let window = single::<Window>(app);
    let text = match &logical_key {
        Key::Character(text) => Some(text.clone()),
        _ => None,
    };
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key,
        text,
        repeat: false,
        state,
        window,
    });
    run_ticks(app, 2);
}

fn press_escape(app: &mut App) {
    press_key(app, KeyCode::Escape, Key::Escape);
    run_ticks(app, 3);
}

fn is_in_menu(app: &App) -> bool {
    let state = app.world().resource::<State<ApplicationState>>();
    state.get() == &ApplicationState::Menu
}

/// Returns everything the player wanted to do since the last time this was called.
fn take_commands(app: &mut App) -> Vec<PlayerCommand> {
    let commands = take_sent::<IssuedPlayerCommand>(app).into_iter();
    commands.map(|x| x.command).collect()
}

#[test]
fn nothing_is_displayed_without_a_reason() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let expected = [
        &[FRAME_RATE, "Sim: ..."],
        button_bar::ALL.as_slice(),
        &[evil_gates::DEV_TOOLS],
    ]
    .concat();
    assert_eq!(expected, visible_text(&app));
}

#[test]
fn simulation_speed_is_measured_unless_it_is_paused() {
    let mut app = create_app();
    run_ticks(&mut app, 20);
    let text = visible_text(&app)[1];
    assert!(text.starts_with("Sim: 10 (~"), "{text}");

    let mut text_after_ticks = |is_paused, ticks| {
        set_paused(&mut app, is_paused);
        run_ticks(&mut app, ticks);
        visible_text(&app)[1].to_string()
    };
    assert_eq!("Sim: paused", text_after_ticks(true, 20));
    // The break doesn't count as a slow tick
    assert_eq!("Sim: ...", text_after_ticks(false, 5));
    assert!(text_after_ticks(false, 15).starts_with("Sim: 10 (~"));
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
    select(&mut app, "Our Station");
    let mut is_mouse_over_ui = |text: &str| {
        let position = find_text(&app, text).center();
        send_event(&mut app, egui::Event::PointerMoved(position));
        run_ticks(&mut app, 3);
        let state = app.world().resource::<State<MouseCursorOverUiState>>();
        state.get() == &MouseCursorOverUiState::OverUI
    };
    assert!(is_mouse_over_ui("In sector [0,0]"));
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
    press_escape(&mut app);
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

    // It's time to play, so there's no reason to open the menu again
    assert!(!is_visible(&app, "Rusty Space"));
    assert!(!is_visible(&app, "Save (F5)"));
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
fn planets_and_stars_are_described() {
    let mut app = create_app_with(
        |_| {},
        |universe, _| {
            let sector = universe.sectors.add(RIGHT_SECTOR);
            let gas_giant = CelestialKindSaveData::GasGiant {
                resources: Vec::new(),
            };
            let sun = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
            let earth = CelestialMass::EarthMass(EarthMass::from_earth_mass(1, 0));
            let moon = CelestialMass::EarthMass(EarthMass::from_earth_mass(0, 1_200));
            let jupiter = CelestialMass::EarthMass(EarthMass::from_earth_mass(318, 0));
            for (name, kind, mass, distance) in [
                ("Sun", CelestialKindSaveData::Star, sun, 0.0),
                (
                    "Earth",
                    CelestialKindSaveData::Terrestrial {
                        ores: vec![IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID],
                    },
                    earth,
                    240.0,
                ),
                (
                    "Moon",
                    CelestialKindSaveData::Terrestrial {
                        ores: vec![IRON_ORE_ITEM_ID],
                    },
                    moon,
                    240.0,
                ),
                ("Jupiter", gas_giant, jupiter, 400.0),
            ] {
                let mut celestial = SectorCelestialBuilder::new(kind, Vec2::new(distance, 0.0));
                celestial.name = name.to_string();
                sector.with_celestial(celestial.with_mass(mass));
            }
        },
    );

    for (name, mass, kind) in [
        ("Sun", "Mass: 1 solar mass", "Class: G (yellow)"),
        ("Earth", "Mass: 1 earth mass", "Surface: Oceans"),
        ("Moon", "Mass: 0.012 earth masses", "Surface: Rock"),
        ("Jupiter", "Mass: 318 earth masses", "Surface: Cold gas"),
    ] {
        let entity = select(&mut app, name);
        find_text(&app, mass);
        find_text(&app, kind);
        // Stars don't have a surface, and planets don't have a class
        let is_star = name == "Sun";
        assert_eq!(is_star, is_visible(&app, "Class:"));
        assert_eq!(!is_star, is_visible(&app, "Surface:"));
        // There's no way to build solar panels on a gas giant
        let is_solid = ["Earth", "Moon"].contains(&name);
        assert_eq!(is_solid, is_visible(&app, "Sunlight: 100 %"));
        assert_eq!(
            name == "Earth",
            is_visible(&app, "Ores: Iron Ore, Copper Ore")
        );
        assert_eq!(is_solid, is_visible(&app, "Ores: Iron Ore"));
        deselect(&mut app, entity);
    }

    select(&mut app, "Our Ship");
    assert!(!is_visible(&app, "Mass:"));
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
    deselect(&mut app, ship);

    select_busy_ship(&mut app, "Their Ship");
    assert!(!visible_text(&app).contains(&"x"));
    assert!(!is_visible(&app, "Self-Destruct"));
}

fn change_role(app: &App, ship: Entity, role: ShipRole, cancel_tasks: bool) -> PlayerCommand {
    PlayerCommand::ChangeRole {
        ship: get::<Ship>(app, ship).id(),
        role,
        cancel_tasks,
    }
}

#[test]
fn owners_choose_the_role_of_their_ships() {
    let mut app = create_app();
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let ores = vec![IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID];
    app.world_mut()
        .entity_mut(sector)
        .insert(SectorWithAsteroids::new(Vec2::X, ores));
    let ship = select(&mut app, "Our Ship");
    let equipment = AsteroidMiner {
        amount_per_second: 1,
    };
    app.world_mut().entity_mut(ship).insert(equipment);

    click(&mut app, "Hold Position");
    let options = [
        "Hold Position",
        "Mine Crystal Ore",
        "Mine Iron Ore",
        "Seller",
        "Station Trader",
        "Supplier",
        "Trade",
    ];
    let text = visible_text(&app);
    assert!(text.ends_with(&options), "{text:?}");

    click(&mut app, "Mine Iron Ore");
    let role = ShipRole::MineAsteroids {
        ore: IRON_ORE_ITEM_ID,
    };
    let expected = vec![change_role(&app, ship, role, false)];
    assert_eq!(expected, take_commands(&mut app));
    deselect(&mut app, ship);

    select(&mut app, "Their Ship");
    click(&mut app, "Role: Hold Position");
    assert!(!is_visible(&app, "Trade"));
}

fn assign(app: &App, ship: Entity, assignment: TradeAssignment) -> Vec<PlayerCommand> {
    let role = ShipRole::AssignedTrade(assignment);
    vec![change_role(app, ship, role, false)]
}

fn is_ticked(assignment: &mut TradeAssignment) -> &mut bool {
    assignment.at_any_price().unwrap()
}

/// Nothing executes commands in here, so the UI only remembers them for as long as the game is paused.
#[test]
fn ships_can_be_assigned_to_a_building() {
    let mut app = create_app();
    let station = find_by_name(&mut app, "Our Station");
    let station = get::<Station>(&app, station).id;
    let ship = select(&mut app, "Our Ship");
    // It has to stay the same job, so nobody needs to decide what happens to its tasks
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);

    click(&mut app, "Hold Position");
    click(&mut app, "Seller");
    assert!(take_commands(&mut app).is_empty());
    click(&mut app, "Choose one");
    assert!(!is_visible(&app, "Generator of"));
    assert!(!is_visible(&app, "Their Station"));
    click(&mut app, "Our Station");
    let expected = assign(&app, ship, TradeAssignment::Seller { station });
    assert_eq!(expected, take_commands(&mut app));
    assert!(!is_visible(&app, "Deliver without profit"));

    // It continues to work for the same station
    click(&mut app, "Seller");
    click(&mut app, "Station Trader");
    let mut trader = TradeAssignment::StationTrader {
        station,
        at_any_price: true,
    };
    assert_eq!(assign(&app, ship, trader), take_commands(&mut app));

    click(&mut app, "Deliver without profit");
    *is_ticked(&mut trader) = false;
    assert_eq!(assign(&app, ship, trader), take_commands(&mut app));

    click(&mut app, "Station Trader");
    click(&mut app, "Supplier");
    let mut supplier = TradeAssignment::Supplier {
        building: SuppliedBuilding::Station(station),
        at_any_price: false,
    };
    assert_eq!(assign(&app, ship, supplier), take_commands(&mut app));

    click(&mut app, "Our Station");
    click(&mut app, "Generator of [0,0]");
    if let TradeAssignment::Supplier { building, .. } = &mut supplier {
        *building = SuppliedBuilding::Generator(LEFT_SECTOR);
    }
    assert_eq!(assign(&app, ship, supplier), take_commands(&mut app));
    assert!(is_visible(&app, "Generator of [0,0]"));

    // Generators don't sell anything
    click(&mut app, "Supplier");
    click(&mut app, "Seller");
    assert!(take_commands(&mut app).is_empty());
    assert!(is_visible(&app, "Choose one"));
}

/// They don't need a station, but only the ones that are able to do something with a wreck are available.
#[test]
fn recyclers_may_have_a_station() {
    let mut app = create_app_with(
        |station| {
            station.with_recycling(1, RECYCLING_MODULE_T1_ID);
        },
        |universe, player| {
            universe
                .stations
                .add(left(0.0, 200.0), "Useless Station", player)
                .with_basic_modules();
        },
    );
    let station = find_by_name(&mut app, "Our Station");
    let station = get::<Station>(&app, station).id;
    let ship = select(&mut app, "Our Ship");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);
    click(&mut app, "Hold Position");
    assert!(!is_visible(&app, "Recycler"));
    press_escape(&mut app);
    app.world_mut().entity_mut(ship).insert(TractorBeam);
    run_ticks(&mut app, 5);

    click(&mut app, "Hold Position");
    click(&mut app, "Recycler");
    let role = |station| ShipRole::Recycle { station };
    let expected = vec![change_role(&app, ship, role(None), false)];
    assert_eq!(expected, take_commands(&mut app));

    click(&mut app, "Closest to the wreck");
    assert!(!is_visible(&app, "Their Station"));
    assert!(!is_visible(&app, "Useless Station"));
    click(&mut app, "Our Station");
    let expected = vec![change_role(&app, ship, role(Some(station)), false)];
    assert_eq!(expected, take_commands(&mut app));
}

const PICK: &str = "Pick station";
const PICKER_HINT: &str = "Click on a station";

fn click_on_map(app: &mut App, sector: Hex, position: Vec2) {
    // There aren't any windows over there
    move_mouse(app, egui::pos2(1000.0, 500.0));
    point_at(app, sector, position);
    let window = single::<Window>(app);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        });
        app.update();
    }
    run_ticks(app, 5);
}

#[test]
fn stations_can_be_picked_on_the_map() {
    let mut app = create_app();
    let ship = select(&mut app, "Our Ship");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, PICK));
    click(&mut app, "Hold Position");
    click(&mut app, "Seller");

    click(&mut app, PICK);
    // Nobody is going to find a station inside this window
    assert!(!is_visible(&app, PICKER_HINT));
    move_mouse(&mut app, egui::pos2(1000.0, 500.0));
    run_ticks(&mut app, 3);
    assert!(is_visible(&app, PICKER_HINT));

    let station = find_by_name(&mut app, "Our Station");
    // Nothing is ever drawn in here, so this wouldn't happen on its own
    let transform = GlobalTransform::from(*get::<Transform>(&app, station));
    let mut entity = app.world_mut().entity_mut(station);
    entity.insert((transform, InheritedVisibility::VISIBLE));
    let station = get::<Station>(&app, station).id;
    click_on_map(&mut app, LEFT_SECTOR, Vec2::new(0.0, 100.0));
    let expected = assign(&app, ship, TradeAssignment::Seller { station });
    assert_eq!(expected, take_commands(&mut app));
    assert!(!is_visible(&app, PICKER_HINT));
    assert!(is_visible(&app, "Our Station"));
}

#[rstest]
#[case::escape(press_escape)]
#[case::click_on_nothing(|x: &mut App| click_on_map(x, LEFT_SECTOR, Vec2::new(300.0, 0.0)))]
#[case::same_button(|x: &mut App| click(x, PICK))]
#[case::other_role(|x: &mut App| {
    click(x, "Seller");
    click(x, "Hold Position");
})]
fn picking_a_station_can_be_cancelled(#[case] cancel: fn(&mut App)) {
    let mut app = create_app();
    let ship = select(&mut app, "Our Ship");
    click(&mut app, "Hold Position");
    click(&mut app, "Seller");
    click(&mut app, PICK);
    assert!(app.world().resource::<BuildingPicker>().is_active());
    cancel(&mut app);
    assert!(!app.world().resource::<BuildingPicker>().is_active());
    assert!(!is_visible(&app, PICKER_HINT));

    assert!(app.world().get::<EntityIsSelected>(ship).is_some());
    assert!(!is_visible(&app, "Continue (Esc)"));
    assert!(take_commands(&mut app).is_empty());
    // The next one opens the menu again
    press_escape(&mut app);
    assert!(is_visible(&app, "Continue (Esc)"));
}

/// The ship is on its way to somewhere, and we've just picked another role for it.
fn create_app_with_busy_ship() -> (App, Entity) {
    let mut app = create_app();
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let ship = select(&mut app, "Our Ship");
    enqueue(&mut app, ship, [move_to(sector, Vec2::ZERO).into()]);

    click(&mut app, "Hold Position");
    click(&mut app, "Trade");
    assert!(is_visible(&app, "There are still open tasks"));
    assert!(take_commands(&mut app).is_empty());
    (app, ship)
}

fn drop_tasks(app: &mut App, ship: Entity) {
    let mut queue = app.world_mut().get_mut::<TaskQueue>(ship).unwrap();
    queue.queue.clear();
    run_ticks(app, 5);
}

#[rstest]
#[case::finish("Finish them first", Some(false))]
#[case::drop("Drop them", Some(true))]
#[case::never_mind("Never mind", None)]
fn players_decide_what_happens_to_open_tasks(
    #[case] answer: &str,
    #[case] cancel_tasks: Option<bool>,
) {
    let (mut app, ship) = create_app_with_busy_ship();
    click(&mut app, answer);
    let expected: Vec<_> = cancel_tasks
        .map(|x| change_role(&app, ship, ShipRole::Trade, x))
        .into_iter()
        .collect();
    assert_eq!(expected, take_commands(&mut app));
    assert!(!is_visible(&app, "There are still open tasks"));
}

#[test]
fn there_is_nothing_to_decide_once_all_tasks_are_done() {
    let (mut app, ship) = create_app_with_busy_ship();
    drop_tasks(&mut app, ship);
    let expected = vec![change_role(&app, ship, ShipRole::Trade, false)];
    assert_eq!(expected, take_commands(&mut app));
    assert!(!is_visible(&app, "There are still open tasks"));
}

/// Otherwise, ships could change their role a long time after everyone has forgotten about it.
#[test]
fn looking_at_something_else_means_never_mind() {
    let (mut app, ship) = create_app_with_busy_ship();
    deselect(&mut app, ship);
    select(&mut app, "Our Ship");
    assert!(!is_visible(&app, "There are still open tasks"));
    assert!(is_visible(&app, "Hold Position"));

    drop_tasks(&mut app, ship);
    assert!(take_commands(&mut app).is_empty());
}

/// Ships do that until they get something else to do, so there's nothing to finish.
#[test]
fn following_somebody_is_not_an_open_task() {
    let mut app = create_app();
    let target = find_by_name(&mut app, "Their Ship").into();
    let ship = select(&mut app, "Our Ship");
    enqueue(&mut app, ship, [Follow { target }.into()]);
    click(&mut app, "Hold Position");
    click(&mut app, "Trade");
    let expected = vec![change_role(&app, ship, ShipRole::Trade, false)];
    assert_eq!(expected, take_commands(&mut app));
}

/// Commands are only executed once the game continues. Until then, it should look like that has already happened.
#[test]
fn roles_can_be_changed_during_a_break() {
    let mut app = create_app();
    let ship = select(&mut app, "Our Ship");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);

    // Nobody has to remember what the ship was doing before
    for (previous, name, role) in [
        ("Hold Position", "Trade", ShipRole::Trade),
        ("Trade", "Hold Position", ShipRole::HoldPosition),
        ("Hold Position", "Trade", ShipRole::Trade),
    ] {
        click(&mut app, previous);
        click(&mut app, name);
        let expected = vec![change_role(&app, ship, role, false)];
        assert_eq!(expected, take_commands(&mut app));

        deselect(&mut app, ship);
        select(&mut app, "Our Ship");
        assert!(is_visible(&app, name));
        assert!(!is_visible(&app, previous));
    }

    // Nothing executes these commands in here, so this is still the actual role of the ship
    set_paused(&mut app, false);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "Hold Position"));
}

/// The position of a text within the table for modules. Every row has the same buttons for each tier.
fn find_in_row(app: &App, module: &str, text: &str, tier: usize) -> egui::Pos2 {
    let is_same_row = |a: &egui::Rect, b: &egui::Rect| (a.center().y - b.center().y).abs() < 4.0;
    let buttons = find_all(app, "+");
    let row = find_all(app, module)
        .into_iter()
        .find(|x| buttons.iter().any(|button| is_same_row(x, button)))
        .unwrap_or_else(|| panic!("There's no row for {module}: {:#?}", visible_text(app)));
    let mut result = find_all(app, text);
    result.retain(|x| is_same_row(x, &row));
    result.sort_by(|a, b| a.left().total_cmp(&b.left()));
    result[tier].center()
}

fn click_in_row(app: &mut App, module: &str, text: &str, tier: usize) {
    let position = find_in_row(app, module, text, tier);
    click_at(app, position);
}

fn storage(amount: u32) -> (ConstructableModuleId, u32) {
    let module = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
    (module, amount)
}

fn change_modules(
    app: &App,
    station: Entity,
    amounts: impl IntoIterator<Item = (ConstructableModuleId, u32)>,
    build_order: &[ConstructableModuleId],
) -> Vec<PlayerCommand> {
    vec![PlayerCommand::ChangeModules {
        station: get::<Station>(app, station).id,
        changes: ModuleChanges {
            amounts: amounts.into_iter().collect(),
            build_order: build_order.to_vec(),
            cancelled: Default::default(),
        },
    }]
}

/// The game is paused, so it should look as if everything has already happened.
#[test]
fn modules_are_changed_all_at_once() {
    let mut app = create_app();
    set_paused(&mut app, true);
    let station = select(&mut app, "Our Station");
    assert!(is_visible(&app, "Docking Bay"));
    assert!(is_visible(&app, "Goods"));

    click(&mut app, "Change Modules");
    assert!(!is_visible(&app, "Undo"));
    click(&mut app, "Apply");
    assert!(take_commands(&mut app).is_empty(), "Nothing has changed");

    click_in_row(&mut app, "Storage", "+", 0);
    click_in_row(&mut app, "Storage", "+", 0);
    find_in_row(&app, "Storage", "2 ➡ 4", 0);
    click_in_row(&mut app, "Docking Bay", "−", 0);
    find_in_row(&app, "Docking Bay", "2 ➡ 1", 0);
    assert_eq!(2, find_all(&app, "Storage (T0)").len());
    assert!(is_visible(&app, "Docking Bay: 1 x T0"));
    assert!(
        take_commands(&mut app).is_empty(),
        "There's a button for that"
    );

    click(&mut app, "Apply 2 changes");
    let docking_bay = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let amounts = [storage(4), (docking_bay, 1)];
    let storage = storage(1).0;
    let expected = change_modules(&app, station, amounts, &[storage, storage]);
    assert_eq!(expected, take_commands(&mut app));
    find_in_row(&app, "Storage", "2 ➡ 4", 0);
    find_in_row(&app, "Docking Bay", "2 ➡ 1", 0);
    assert!(is_visible(&app, "Apply"));
    assert!(!is_visible(&app, "Apply "));

    click(&mut app, CLOSE);
    assert!(!is_visible(&app, "Build Order"));
    deselect(&mut app, station);
    select(&mut app, "Their Station");
    assert!(is_visible(&app, "Goods"));
    assert!(!is_visible(&app, "Change Modules"));
}

#[test]
fn changes_to_modules_can_be_undone() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");

    click_in_row(&mut app, "Storage", "+", 0);
    click_in_row(&mut app, "Docking Bay", "+", 0);
    click_in_row(&mut app, "Storage", "Undo", 0);
    find_in_row(&app, "Storage", "2", 0);
    assert!(is_visible(&app, "Apply 1 change"));

    // Doing the opposite works as well
    click_in_row(&mut app, "Docking Bay", "−", 0);
    assert!(!is_visible(&app, "Apply "));

    click_in_row(&mut app, "Storage", "−", 0);
    click(&mut app, "Discard");
    find_in_row(&app, "Storage", "2", 0);
    assert!(!is_visible(&app, "Apply "));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn icons_of_stations_can_be_changed() {
    let mut app = create_app();
    set_paused(&mut app, true);
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    click(&mut app, "Change Icon");
    // It's a popup, so there's still something behind it
    assert!(is_visible(&app, "Station Icon"));
    assert!(is_visible(&app, "Build Order"));

    // The images themselves don't have any text
    let first_below =
        |app: &App, title: &str| find_text(app, title).left_bottom() + egui::vec2(12.0, 16.0);
    let position = first_below(&app, "Everything Else");
    click_at(&mut app, position);
    click(&mut app, "Sub-Icons (0 of 6)");
    let position = first_below(&app, "Signs");
    click_at(&mut app, position);
    assert!(is_visible(&app, "Sub-Icons (1 of 6)"));
    assert!(is_visible(&app, "Drag a corner to resize it"));

    // It's still the same tab
    let position = find_text(&app, "Signs").right_center() + egui::vec2(50.0, 0.0);
    click_at(&mut app, position);
    assert!(is_visible(&app, "Drag icons to move them"));
    assert!(is_visible(&app, "Signs"));

    click(&mut app, "Done");
    assert!(!is_visible(&app, "Station Icon"));
    assert!(is_visible(&app, "Build Order"));
    assert!(take_commands(&mut app).is_empty());
    click(&mut app, "Apply 1 change");
    let sub_icon = SubIcon {
        image: IconImage::Sign(IconSign::One),
        position: Vec2::new(4.8, 8.5),
        size: SubIcon::DEFAULT_SIZE,
    };
    let expected = PlayerCommand::ChangeStationIcon {
        station: get::<Station>(&app, station).id,
        icon: StationIcon {
            main_image: Some(IconImage::Picture(IconPicture::Fighter)),
            main_position: Vec2::ZERO,
            sub_icons: vec![sub_icon],
        },
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(!is_visible(&app, "Apply "));

    // The game is paused, so it should look as if it has already happened
    click(&mut app, "Change Icon");
    click(&mut app, "Sub-Icons (1 of 6)");

    // The key for the menu closes one thing at a time
    press_escape(&mut app);
    assert!(!is_visible(&app, "Station Icon"));
    assert!(is_visible(&app, "Build Order"));
    assert!(!is_visible(&app, "Continue (Esc)"));
    press_escape(&mut app);
    assert!(is_visible(&app, "Continue (Esc)"));
}

/// Nobody should have to search for them, and every image can be used for both.
#[test]
fn all_images_are_available_in_both_tabs() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    click(&mut app, "Change Icon");
    for tab in ["Main Icon", "Sub-Icons (0 of 6)"] {
        click(&mut app, tab);
        let titles = ["Goods", "Signs", "Ship Modules", "Everything Else"];
        let positions = titles.map(|x| find_text(&app, x).top());
        assert!(positions.is_sorted(), "{positions:?}");
    }
    let everything_else = find_text(&app, "Everything Else").left_bottom();
    click_at(&mut app, everything_else + egui::vec2(12.0, 16.0));
    assert!(is_visible(&app, "Sub-Icons (1 of 6)"));

    click(&mut app, "Main Icon");
    let signs = find_text(&app, "Signs").left_bottom();
    click_at(&mut app, signs + egui::vec2(12.0, 16.0));
    click(&mut app, CLOSE);
    click(&mut app, "Apply 1 change");
    let commands = take_commands(&mut app);
    let [PlayerCommand::ChangeStationIcon { icon, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    assert_eq!(Some(IconImage::Sign(IconSign::One)), icon.main_image);
    let sub_icon = icon.sub_icons[0].image;
    assert_eq!(IconImage::Picture(IconPicture::Fighter), sub_icon);
}

#[test]
fn stations_keep_some_storage() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    click_in_row(&mut app, "Storage", "−", 0);
    click_in_row(&mut app, "Storage", "−", 0);
    find_in_row(&app, "Storage", "2 ➡ 1", 0);

    // Explanations only show up once the mouse has been there for a moment
    let button = find_in_row(&app, "Storage", "−", 0);
    move_mouse(&mut app, button + egui::vec2(1.0, 0.0));
    run_ticks(&mut app, 10);
    assert!(is_visible(&app, "Stations need to keep some storage"));
}

#[test]
fn old_modules_stay_until_the_new_ones_are_done() {
    let mut app = create_app();
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    click_in_row(&mut app, "Storage", "−", 0);
    assert!(is_visible(&app, "Torn Down Right Away"));
    click_in_row(&mut app, "Storage", "+", 1);
    assert!(!is_visible(&app, "Torn Down Right Away"));
    let text = "Storage (T1), then tear down 1 x T0";
    assert!(is_visible(&app, text));

    click(&mut app, "Apply 1 change");
    let mut state = SystemState::<ConstructableModules>::new(app.world_mut());
    let modules = state.get(app.world()).unwrap();
    let lines = modules.lines();
    let line = lines.iter().find(|x| x.kind == ModuleKind::Storage);
    let better_one = line.unwrap().tiers[1].unwrap();
    let amounts = [storage(1), (better_one, 1)];
    let expected = change_modules(&app, station, amounts, &[better_one]);
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn build_orders_can_be_changed() {
    let shipyard = ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    let add_modules = |station: &mut IndividualStationBuilder| {
        station.with_construction_site(vec![storage(1).0, shipyard]);
    };
    let mut app = create_app_with(add_modules, |_, _| {});
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    let arrows = |app: &App| find_all(app, "⬆");
    assert_eq!(2, arrows(&app).len());

    // Nothing comes before the first one
    let first = arrows(&app)[0].center();
    click_at(&mut app, first);
    assert!(!is_visible(&app, "Apply "));

    let second = arrows(&app)[1].center();
    click_at(&mut app, second);
    click(&mut app, "Apply 1 change");
    let order = [shipyard, storage(1).0];
    let expected = change_modules(&app, station, [], &order);
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn modules_can_be_built_later() {
    let shipyard = ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    let docking_bay = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let add_modules = |station: &mut IndividualStationBuilder| {
        station.with_construction_site(vec![storage(1).0, shipyard, docking_bay]);
    };
    let mut app = create_app_with(add_modules, |_, _| {});
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    let arrow = |app: &App, index: usize| find_all(app, "⬇")[index].center();

    // Nothing comes after the last one
    let last = arrow(&app, 2);
    click_at(&mut app, last);
    assert!(!is_visible(&app, "Apply "));

    for index in 0..2 {
        let next = arrow(&app, index);
        click_at(&mut app, next);
    }
    click(&mut app, "Apply 1 change");
    let order = [shipyard, docking_bay, storage(1).0];
    let expected = change_modules(&app, station, [], &order);
    assert_eq!(expected, take_commands(&mut app));
}

/// Every click is another entry, so there may be something else in between.
#[test]
fn the_same_module_may_be_queued_several_times() {
    let docking_bay = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let mut app = create_app();
    set_paused(&mut app, true);
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    for module in ["Storage", "Docking Bay", "Storage", "Storage"] {
        click_in_row(&mut app, module, "+", 0);
    }
    assert!(is_visible(&app, "modules now, 4 modules queued"));
    let rows = |app: &App| {
        let mut rows: Vec<_> = ["Storage (T0)", "Docking Bay (T0)"]
            .into_iter()
            .flat_map(|x| find_all(app, x).into_iter().map(move |y| (y.top(), x)))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, x)| &x[..1]).collect::<String>()
    };
    assert_eq!("SDSS", rows(&app));

    // Moving something past its own kind wouldn't change anything
    let last = find_all(&app, "⬆")[3].center();
    click_at(&mut app, last);
    assert_eq!("SSDS", rows(&app));

    // One less means that the last one gets cancelled
    click_in_row(&mut app, "Storage", "−", 0);
    assert_eq!("SSD", rows(&app));
    click_in_row(&mut app, "Docking Bay", "+", 0);
    assert_eq!("SSDD", rows(&app));

    click(&mut app, "Apply 2 changes");
    let storage_id = storage(1).0;
    let order = [storage_id, storage_id, docking_bay, docking_bay];
    let expected = change_modules(&app, station, [storage(4), (docking_bay, 4)], &order);
    assert_eq!(expected, take_commands(&mut app));
    assert_eq!("SSDD", rows(&app));
}

#[test]
fn single_entries_of_the_build_order_can_be_removed() {
    let docking_bay = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let add_modules = |station: &mut IndividualStationBuilder| {
        let storage = storage(1).0;
        station.with_construction_site(vec![storage, docking_bay, storage]);
        station.construction_site.as_mut().unwrap().queue[0].next_step = 1;
    };
    let mut app = create_app_with(add_modules, |_, _| {});
    set_paused(&mut app, true);
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");

    // The first one is already under construction, and pressing Undo brings it back
    let first = find_all(&app, "x")[0].center();
    click_at(&mut app, first);
    assert!(!is_visible(&app, " % done"));
    assert!(is_visible(&app, "Apply 1 change"));
    click_in_row(&mut app, "Storage", "Undo", 0);
    assert!(is_visible(&app, " % done"));
    assert!(!is_visible(&app, "Apply "));

    click_at(&mut app, first);
    let height = |app: &App, text: &str| find_text(app, text).top();
    assert!(height(&app, "Docking Bay (T0)") < height(&app, "Storage (T0)"));
    click(&mut app, "Apply 1 change");
    let site = get::<Station>(&app, station).construction_site.unwrap();
    let started = get::<common::components::ConstructionSite>(&app, site.into()).build_order[0].id;
    let mut expected = change_modules(&app, station, [storage(3)], &[docking_bay, storage(1).0]);
    if let PlayerCommand::ChangeModules { changes, .. } = &mut expected[0] {
        changes.cancelled.insert(started);
    }
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn ctrl_moves_modules_to_the_top_and_the_bottom() {
    let docking_bay = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let shipyard = ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    let add_modules = |station: &mut IndividualStationBuilder| {
        station.with_construction_site(vec![storage(1).0, docking_bay, shipyard]);
    };
    let mut app = create_app_with(add_modules, |_, _| {});
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    let order = |app: &App| {
        let mut names = ["Storage (T0)", "Docking Bay (T0)", "Shipyard (T0)"];
        names.sort_by(|a, b| find_text(app, a).top().total_cmp(&find_text(app, b).top()));
        names.map(|x| &x[..2]).concat()
    };
    assert_eq!("StDoSh", order(&app));

    change_key(
        &mut app,
        KeyCode::ControlLeft,
        Key::Control,
        ButtonState::Pressed,
    );
    let last = find_all(&app, "⬆")[2].center();
    click_at(&mut app, last);
    assert_eq!("ShStDo", order(&app));
    let first = find_all(&app, "⬇")[0].center();
    click_at(&mut app, first);
    click_at(&mut app, first);
    assert_eq!("DoShSt", order(&app));

    click(&mut app, "Apply 1 change");
    let expected = change_modules(&app, station, [], &[docking_bay, shipyard, storage(1).0]);
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn started_modules_can_be_built_later() {
    let shipyard = ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    let add_modules = |station: &mut IndividualStationBuilder| {
        station.with_construction_site(vec![shipyard, storage(1).0]);
        let site = station.construction_site.as_mut().unwrap();
        site.queue[0].next_step = 1;
        site.queue[0].progress = 10.0;
    };
    let mut app = create_app_with(add_modules, |_, _| {});
    set_paused(&mut app, true);
    let station = select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    let first = find_all(&app, "⬇")[0].center();
    let is_first = |app: &App, text: &str| {
        let text = find_text(app, text);
        (text.center().y - first.y).abs() < 8.0
    };
    assert!(is_first(&app, "Shipyard (T0), 1 % done"));
    click_at(&mut app, first);
    assert!(is_first(&app, "Storage (T0)"));
    assert!(is_visible(&app, " % done"));

    click(&mut app, "Apply 1 change");
    let expected = change_modules(&app, station, [], &[storage(1).0, shipyard]);
    assert_eq!(expected, take_commands(&mut app));
}

#[test]
fn repairs_are_part_of_the_build_order() {
    let add_repairs = |station: &mut IndividualStationBuilder| {
        station.with_construction_site(Vec::new());
        station.construction_site.as_mut().unwrap().repairs = Some(StationRepairs {
            hull_points: 1_000,
            required_build_power: 200,
            materials: Vec::new(),
            progress: 50.0,
            next_step: 3,
        });
    };
    let mut app = create_app_with(add_repairs, |_, _| {});
    set_paused(&mut app, true);
    select(&mut app, "Our Station");
    find_text(&app, "25 %");
    click(&mut app, "Construction");
    assert_text_below(&app, "Repairs", &["50 / 200"]);
    click(&mut app, "Change Modules");
    assert!(is_visible(&app, "Repairs, 25 % done"));
    assert!(!is_visible(&app, "There's nothing to build"));
}

/// Nothing disappears just because somebody presses a button once too often.
#[test]
fn rows_stay_until_they_are_removed() {
    let mut app = create_app_with_new_station();
    for module in ["Docking Bay", "Storage"] {
        find_in_row(&app, module, "0", 0);
    }
    assert!(!is_visible(&app, "Remove"));

    add_module(&mut app, "Wafer Production");
    find_in_row(&app, "Wafer Production", "0", 0);
    assert!(is_visible(&app, "There's nothing to build"));
    click_in_row(&mut app, "Wafer Production", "+", 1);
    click_in_row(&mut app, "Wafer Production", "−", 1);
    find_in_row(&app, "Wafer Production", "0", 0);
    assert!(is_visible(&app, "There's nothing to build"));
    let row_height = |module: &str| find_in_row(&app, module, "+", 0).y;
    let rows = ["Wafer Production", "Docking Bay", "Storage"].map(row_height);
    assert!(rows.is_sorted(), "{rows:?}");

    click_in_row(&mut app, "Wafer Production", "Remove", 0);
    assert!(!is_visible(&app, "Wafer Production"));
    assert!(!is_visible(&app, "Remove"));

    // Applying something else gets rid of empty rows as well
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    add_module(&mut app, "Wafer Production");
    assert!(!is_visible(&app, "Apply "), "Nothing has changed");
    set_paused(&mut app, true);
    click_in_row(&mut app, "Storage", "+", 0);
    click(&mut app, "Apply 1 change");
    assert!(!is_visible(&app, "Wafer Production"));
}

#[test]
fn defense_modules_need_less_energy() {
    let mut app = create_app_with_new_station();
    add_module(&mut app, "Kinetic Defense");
    click_in_row(&mut app, "Kinetic Defense", "+", 0);
    // Six small and three medium turrets fire once per second
    find_in_row(&app, "Kinetic Defense", "18,000 damage", 0);
    assert!(is_visible(&app, "Buys for its turrets: Ammunition"));
    let energy = |x| format!("The generator needs {x} Energy Cells per minute for these modules.");
    assert!(is_visible(&app, &energy(1)));
    for _ in 0..4 {
        click_in_row(&mut app, "Kinetic Defense", "+", 0);
    }
    assert!(is_visible(&app, &energy(2)));
    click_in_row(&mut app, "Storage", "+", 0);
    assert!(is_visible(&app, &energy(4)));
}

#[test]
fn ctrl_changes_several_modules_at_once() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    change_key(
        &mut app,
        KeyCode::ControlLeft,
        Key::Control,
        ButtonState::Pressed,
    );
    click_in_row(&mut app, "Storage", "+", 0);
    find_in_row(&app, "Storage", "2 ➡ 7", 0);
    click_in_row(&mut app, "Storage", "−", 0);
    find_in_row(&app, "Storage", "2", 0);
    // The last one has to stay
    click_in_row(&mut app, "Storage", "−", 0);
    find_in_row(&app, "Storage", "2 ➡ 1", 0);

    change_key(
        &mut app,
        KeyCode::ControlLeft,
        Key::Control,
        ButtonState::Released,
    );
    click_in_row(&mut app, "Storage", "+", 0);
    find_in_row(&app, "Storage", "2", 0);
}

#[test]
fn missing_goods_can_be_made_at_the_same_station() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    add_module(&mut app, "Wafer Production");
    click_in_row(&mut app, "Wafer Production", "+", 0);
    find_in_row(&app, "Wafer Production", "0 ➡ 1", 0);
    assert!(is_visible(&app, "Sells Wafers"));
    assert!(is_visible(&app, "Buys Silica"));

    click(&mut app, "Make it here");
    assert!(!is_visible(&app, "Buys Silica"));
    click(&mut app, "Apply 2 changes");
    let commands = take_commands(&mut app);
    let [PlayerCommand::ChangeModules { changes, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    let order = ["wafers_production_module_t0", "silica_production_module_t0"]
        .map(|x| ConstructableModuleId::ProductionModule(ProductionModuleId::from_name(x)));
    assert_eq!(order.as_slice(), changes.build_order);
    assert_eq!(2, changes.amounts.len());
}

const SHIP_CONSTRUCTION: &str = "Ship Construction";

/// There are enough materials for a single ship, unless it needs any silica.
fn create_app_with_shipyards(orders: &[(ShipTemplateId, u32)]) -> App {
    let add_shipyard = |station: &mut IndividualStationBuilder| {
        station.with_shipyard(1, SHIPYARD_MODULE_T0_ID);
        for (ship, amount) in orders {
            station.with_ship_order(*ship, *amount);
        }
        station.inventory = Some(InventorySaveData {
            items: vec![(REFINED_METALS_ITEM_ID, 100), (WAFER_ITEM_ID, 100)],
        });
    };
    create_app_with(add_shipyard, |_, _| {})
}

/// The changes the player wanted to make since the last time this was called.
fn take_ship_order_changes(app: &mut App, station: Entity) -> Vec<ShipOrderChange> {
    let expected_station = get::<Station>(app, station).id;
    let commands = take_commands(app).into_iter();
    commands
        .map(|x| match x {
            PlayerCommand::ChangeShipOrders { station, change } if station == expected_station => {
                change
            }
            x => panic!("Unexpected command: {x:?}"),
        })
        .collect()
}

fn order_ships(template: ShipTemplateId, amount: u32) -> ShipOrderChange {
    ShipOrderChange::Add {
        template,
        amount: NonZeroU32::new(amount).unwrap(),
    }
}

/// Fails if there's something else between or after the headline and the expected text.
fn assert_text_below(app: &App, headline: &str, expected: &[&str]) {
    let text = visible_text(app);
    let start = text.iter().position(|x| *x == headline);
    let start = start.unwrap_or_else(|| panic!("{headline} isn't visible: {text:#?}")) + 1;
    let end = text.len().min(start + expected.len());
    assert_eq!(expected, &text[start..end]);
}

#[test]
fn ships_can_be_ordered() {
    let mut app = create_app_with_shipyards(&[]);
    let station = select(&mut app, "Our Station");

    // It's the first one in alphabetical order. Whoever is about to order something wants to know what it takes
    assert!(!is_visible(&app, "Needed for"));
    click(&mut app, "Builder");
    assert!(is_visible(&app, "Needed for 1 x Builder"));
    let options = ["Builder", "Harvester", "Miner", "Transport"];
    let text = visible_text(&app);
    assert!(text.ends_with(&options), "{text:?}");
    click(&mut app, "Harvester");
    let expected = [
        ["Item", "Required", "Missing"],
        ["Refined Metals", "70", "-"],
        ["Silica", "10", "10"],
        ["Wafers", "74", "-"],
    ];
    assert_text_below(&app, "Needed for 1 x Harvester", &expected.concat());

    click(&mut app, "1");
    send_event(&mut app, egui::Event::Text("12".to_string()));
    run_ticks(&mut app, 2);
    let expected = [
        ["Item", "Required", "Missing"],
        ["Refined Metals", "840", "740"],
        ["Silica", "120", "120"],
        ["Wafers", "888", "788"],
    ];
    assert_text_below(&app, "Needed for 12 x Harvester", &expected.concat());
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Order");
    let expected = vec![order_ships(HARVESTER, 12)];
    assert_eq!(expected, take_ship_order_changes(&mut app, station));
    // Nobody wants to order another dozen by accident
    assert!(is_visible(&app, "Needed for 1 x Harvester"));
}

/// Players have to know how much they need to deliver.
#[test]
fn materials_for_many_ships_have_exact_numbers_in_a_tooltip() {
    let mut app = create_app_with_shipyards(&[]);
    select(&mut app, "Our Station");
    click(&mut app, "Builder");
    click(&mut app, "Harvester");
    click(&mut app, "1");
    send_event(&mut app, egui::Event::Text("999".to_string()));
    run_ticks(&mut app, 2);
    find_text(&app, "69.9k");

    let row = find_text(&app, "Refined Metals").center();
    move_mouse(&mut app, row);
    run_ticks(&mut app, 10);
    find_text(&app, "Required: 69930");
    find_text(&app, "Missing: 69830");
}

#[test]
fn the_queue_of_a_shipyard_can_be_changed() {
    let mut app = create_app_with_shipyards(&[(MINER, 20), (TRANSPORTER, 1)]);
    let station = select(&mut app, "Our Station");
    let queue = &get::<Shipyard>(&app, station).queue;
    let ids: Vec<_> = queue.iter().map(|x| x.id).collect();
    assert!(is_visible(&app, "missing materials"));
    click(&mut app, SHIP_CONSTRUCTION);
    let expected = [
        ["⬆", "x", "20 x Miner"],
        ["⬆", "x", "1 x Transport"],
        [
            "Missing Materials",
            "1570 x Refined Metals",
            "1454 x Wafers",
        ],
    ];
    assert_text_below(&app, "Queue", &expected.concat());

    // Only the first arrow is disabled, and it doesn't do anything
    click(&mut app, "⬆");
    assert!(take_commands(&mut app).is_empty());
    click(&mut app, "x");
    let expected = vec![ShipOrderChange::Remove(ids[0])];
    assert_eq!(expected, take_ship_order_changes(&mut app, station));

    let mut shipyard = app.world_mut().get_mut::<Shipyard>(station).unwrap();
    shipyard.queue.reverse();
    run_ticks(&mut app, 2);
    let text = app.world().resource::<VisibleText>().0.iter();
    let second_arrow = text.filter(|(text, _)| text == "⬆").nth(1).unwrap().1;
    click_at(&mut app, second_arrow.center());
    let expected = vec![ShipOrderChange::MoveForward(ids[0])];
    assert_eq!(expected, take_ship_order_changes(&mut app, station));
    deselect(&mut app, station);

    select(&mut app, "Their Station");
    click(&mut app, SHIP_CONSTRUCTION);
    assert_text_below(&app, "Queue", &["20 x Miner", "1 x Transport"]);
    for text in ["⬆", "x", "Missing Materials", "Order"] {
        assert!(!visible_text(&app).contains(&text), "{text}");
    }
}

/// There's exactly enough for the ships inside the queue, and nothing left for anything else.
#[test]
fn materials_for_the_queue_are_not_available_anymore() {
    let mut app = create_app_with_shipyards(&[(TRANSPORTER, 1)]);
    let station = select(&mut app, "Our Station");
    assert!(is_visible(&app, "1 in queue"));
    click(&mut app, SHIP_CONSTRUCTION);
    assert!(!is_visible(&app, "Missing Materials"));
    let expected = [
        ["Item", "Required", "Missing"],
        ["Refined Metals", "60", "30"],
        ["Wafers", "74", "48"],
    ];
    assert_text_below(&app, "Needed for 1 x Builder", &expected.concat());

    let mut shipyard = app.world_mut().get_mut::<Shipyard>(station).unwrap();
    shipyard.queue.clear();
    run_ticks(&mut app, 2);
    let expected = [
        ["Item", "Required", "Missing"],
        ["Refined Metals", "60", "-"],
        ["Wafers", "74", "-"],
    ];
    assert_text_below(&app, "Needed for 1 x Builder", &expected.concat());
    assert!(is_visible(&app, "idle"));
}

/// Commands are only executed once the game continues. Until then, it should look like that has already happened.
#[test]
fn ships_can_be_ordered_during_a_break() {
    let mut app = create_app_with_shipyards(&[(TRANSPORTER, 1)]);
    let station = select(&mut app, "Our Station");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);

    click(&mut app, "Order");
    click(&mut app, "Builder");
    click(&mut app, "Miner");
    click(&mut app, "Order");
    let transporter = ["⬆", "x", "1 x Transport"].as_slice();
    let builder = ["⬆", "x", "1 x Builder"].as_slice();
    let miner = ["⬆", "x", "1 x Miner"].as_slice();
    let expected = [transporter, builder, miner];
    assert_text_below(&app, "Queue", &expected.concat());

    // Orders that nobody knows about yet can be changed as well
    let nth = |app: &App, text: &str, n: usize| {
        let visible_text = app.world().resource::<VisibleText>().0.iter();
        let mut matches = visible_text.filter(|(x, _)| x == text);
        matches.nth(n).unwrap().1.center()
    };
    let last_arrow = nth(&app, "⬆", 2);
    click_at(&mut app, last_arrow);
    let expected = [transporter, miner, builder];
    assert_text_below(&app, "Queue", &expected.concat());
    let last_x = nth(&app, "x", 2);
    click_at(&mut app, last_x);
    assert_text_below(&app, "Queue", &[transporter, miner].concat());

    // The simulation has to end up with exactly the same queue
    let mut queue = get::<Shipyard>(&app, station).queue.clone();
    let mut next_ids = app.world().resource::<NextPersistentIds>().clone();
    for change in take_ship_order_changes(&mut app, station) {
        assert!(change.apply(&mut queue, &mut next_ids));
    }
    let ships: Vec<_> = queue.iter().map(|x| x.template).collect();
    assert_eq!(vec![TRANSPORTER, MINER], ships);

    // Nothing executes these commands in here, so this is still the actual queue
    set_paused(&mut app, false);
    run_ticks(&mut app, 5);
    assert_text_below(
        &app,
        "Queue",
        &[transporter, &["Needed for 1 x Miner"]].concat(),
    );
}

/// In multiplayer, commands have to get to the host and back before they are executed.
#[test]
fn changes_are_visible_until_the_host_has_answered() {
    let mut app = create_app_with_shipyards(&[(TRANSPORTER, 1)]);
    app.init_resource::<CommandOutbox>();
    let station = select(&mut app, "Our Station");
    let ordered_ships = |app: &App| find_all(app, "1 x Builder").len();
    click(&mut app, "Order");
    click(&mut app, "Order");
    run_ticks(&mut app, 20);
    assert_eq!(2, ordered_ships(&app));

    // Nothing executes these commands in here, so the actual queue doesn't contain any of them
    for expected in [1, 0] {
        let mut pending = app.world_mut().resource_mut::<PendingCommands>();
        pending.mark_as_executed(1);
        run_ticks(&mut app, 5);
        assert_eq!(expected, ordered_ships(&app));
    }
    deselect(&mut app, station);

    select(&mut app, "Our Ship");
    click(&mut app, "Hold Position");
    click(&mut app, "Trade");
    run_ticks(&mut app, 20);
    assert!(is_visible(&app, "Trade"));
}

const NEW_STATION_POSITION: Vec2 = Vec2::new(300.0, 0.0);

fn point_at(app: &mut App, coordinates: Hex, position: Vec2) {
    // There's no real mouse in here, so its position would be reset during every frame
    let cameras = app
        .world_mut()
        .query_filtered::<Entity, With<MainCamera>>()
        .iter(app.world())
        .collect::<Vec<_>>();
    for camera in cameras {
        app.world_mut().entity_mut(camera).remove::<MainCamera>();
    }
    let sector = find_sector(app, coordinates);
    app.insert_resource(MouseCursor {
        world_space: Some(get::<Sector>(app, sector).world_pos + position),
        sector_space: Some(MouseSectorPosition {
            coordinates,
            sector_position: SectorPosition::new(sector.into(), position),
        }),
        ..Default::default()
    });
}

fn start_building(app: &mut App) {
    app.world_mut()
        .resource_mut::<NextState<ConstructionMode>>()
        .set(ConstructionMode::On);
    run_ticks(app, 5);
}

/// The player has just chosen a position. The game is paused, so there's no actual station yet.
fn create_app_with_new_station() -> App {
    let add_station = |app: &mut TestApp, player| {
        // Nobody executes any commands in here, so this is what it's going to be
        app.stations.add(left(0.0, 300.0), "Fancy Station", player);
    };
    let mut app = create_app_with(|_| {}, add_station);
    set_paused(&mut app, true);
    start_building(&mut app);
    assert!(is_visible(&app, "Click on the map to place it"));
    assert!(!is_visible(&app, "Apply"));

    click_on_map(&mut app, LEFT_SECTOR, NEW_STATION_POSITION);
    let expected = PlayerCommand::PlaceStation {
        position: left(NEW_STATION_POSITION.x, NEW_STATION_POSITION.y),
        name: "Fancy Station".into(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(!is_visible(&app, "Click on the map to place it"));
    assert!(is_visible(&app, "New Station"));
    app
}

/// Returns the id of the new station.
fn finish_placement(app: &mut App) -> PersistentStationId {
    let station = find_by_name(app, "Fancy Station");
    let station = get::<Station>(app, station).id;
    let faction = app.world().resource::<LocalPlayerFaction>().faction_id;
    app.world_mut().write_message(StationWasPlacedEvent {
        station,
        faction,
        position: left(NEW_STATION_POSITION.x, NEW_STATION_POSITION.y),
    });
    run_ticks(app, 5);
    station
}

/// Players shouldn't notice whether the station has already been placed or not.
#[rstest]
#[case::it_is_already_there(true)]
#[case::the_game_is_paused(false)]
fn new_stations_are_set_up_after_choosing_a_position(#[case] is_placed_first: bool) {
    let mut app = create_app_with_new_station();
    if is_placed_first {
        finish_placement(&mut app);
    }
    assert!(is_visible(&app, "No storage"));
    click(&mut app, "Apply");
    assert!(is_visible(&app, "New Station"), "It's still empty");

    // V would start all over again if nobody was typing
    click(&mut app, "Fancy Station");
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    click_in_row(&mut app, "Storage", "+", 0);
    click_in_row(&mut app, "Storage", "+", 0);
    assert!(!is_visible(&app, "No storage"));
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Apply");
    assert!(!is_visible(&app, "New Station"));
    if !is_placed_first {
        assert!(take_commands(&mut app).is_empty());
    }
    let station = finish_placement(&mut app);
    let commands = take_commands(&mut app);
    let [
        PlayerCommand::RenameStation { station: id, name },
        PlayerCommand::ChangeModules {
            station: changed,
            changes,
        },
    ] = commands.as_slice()
    else {
        panic!("{commands:?}");
    };
    assert_eq!([&station; 2], [id, changed]);
    assert_eq!("Fancy Station".len() + 1, name.len(), "{name}");
    assert_eq!(
        ModuleChanges {
            amounts: [storage(2)].into(),
            build_order: vec![storage(2).0, storage(2).0],
            cancelled: Default::default()
        },
        *changes
    );
}

/// Otherwise, there'd be a lot of empty stations at some point.
#[rstest]
#[case::discard(|app: &mut App| click(app, "Discard"))]
#[case::close(|app: &mut App| click(app, CLOSE))]
#[case::choose_another_position(start_building)]
#[case::change_something_else(|app: &mut App| {
    select(app, "Our Station");
    click(app, "Change Modules");
})]
fn cancelling_removes_new_stations(
    #[case] cancel: impl Fn(&mut App),
    #[values(true, false)] is_placed_first: bool,
) {
    let mut app = create_app_with_new_station();
    if is_placed_first {
        finish_placement(&mut app);
    }
    cancel(&mut app);
    assert!(!is_visible(&app, "Discard removes the station"));
    let station = finish_placement(&mut app);
    let expected = PlayerCommand::RemoveEmptyStation { station };
    assert_eq!(vec![expected], take_commands(&mut app));
}

/// Somebody else might have been faster.
#[test]
fn there_is_nothing_to_set_up_if_the_position_is_not_available_anymore() {
    let mut app = create_app_with_new_station();
    set_paused(&mut app, false);
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, "New Station"));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn players_are_told_why_they_can_not_build_there() {
    const HINT: &str = "Click on the map to place it, press V to cancel.";
    let add_neutral_sector = |app: &mut TestApp, _| {
        app.sectors.add(RIGHT_SECTOR);
    };
    let mut app = create_app_with(|_| {}, add_neutral_sector);
    start_building(&mut app);

    let mut is_problem_visible = |coordinates| {
        point_at(&mut app, coordinates, Vec2::new(200.0, 0.0));
        run_ticks(&mut app, 2);
        assert!(is_visible(&app, HINT));
        is_visible(&app, "generator has to be powered")
    };
    assert!(is_problem_visible(RIGHT_SECTOR));
    assert!(!is_problem_visible(LEFT_SECTOR));
}

/// Same as [create_app], but there's nothing left inside the generator.
fn create_app_without_power() -> App {
    let mut app = create_app();
    let generator = find_by_name(&mut app, GENERATOR);
    let sector = find_sector(&mut app, LEFT_SECTOR);
    for entity in [generator, sector] {
        app.world_mut().entity_mut(entity).remove::<Owner>();
    }
    app
}

#[test]
fn generators_tell_how_long_they_last() {
    let mut app = create_app();
    let generator = select(&mut app, GENERATOR);
    // 10 for the sector, and two stations with four modules each
    assert!(is_visible(&app, "26 / min"));
    assert!(is_visible(&app, "The sector lasts for another 3 minutes"));

    for (amount, expected) in [
        (77, "lasts for another 2 minutes"),
        (51, "lasts for another minute"),
        (25, "lasts for less than a minute"),
    ] {
        set_storage_space(&mut app, generator, ENERGY_CELL_ITEM_ID, 260);
        give(&mut app, generator, ENERGY_CELL_ITEM_ID, amount);
        run_ticks(&mut app, 2);
        assert!(is_visible(&app, expected), "{:#?}", visible_text(&app));
    }

    let mut app = create_app_without_power();
    select(&mut app, GENERATOR);
    assert!(is_visible(&app, "Dormant"));
    assert!(is_visible(&app, "26 / min"));
}

/// Nobody should have to claim the sector first to find out about that.
#[test]
fn generators_warn_about_asteroids() {
    const WARNING: &str = "would destroy any station";
    for mut app in [create_app(), create_app_without_power()] {
        select(&mut app, GENERATOR);
        assert!(!is_visible(&app, WARNING));

        let sector = find_sector(&mut app, LEFT_SECTOR);
        let asteroids = SectorWithAsteroids::new(Vec2::X, vec![IRON_ORE_ITEM_ID]);
        app.world_mut().entity_mut(sector).insert(asteroids);
        run_ticks(&mut app, 2);
        assert!(is_visible(&app, WARNING));
    }
}

#[test]
fn players_decide_whether_their_traders_supply_a_generator() {
    let supply = |is_enabled| PlayerCommand::SupplyGenerator {
        sector: LEFT_SECTOR,
        is_enabled,
    };
    for mut app in [create_app(), create_app_without_power()] {
        let generator = select(&mut app, GENERATOR);
        click(&mut app, SUPPLY_BOX);
        assert_eq!(vec![supply(false)], take_commands(&mut app));

        // Nobody executes these commands in here
        let mut generator = app.world_mut().get_mut::<Generator>(generator).unwrap();
        generator.suppliers.clear();
        run_ticks(&mut app, 2);
        click(&mut app, SUPPLY_BOX);
        assert_eq!(vec![supply(true)], take_commands(&mut app));
    }

    let mut app = create_app();
    let generator = select(&mut app, GENERATOR);
    let their_station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, their_station).faction_id;
    app.world_mut()
        .entity_mut(generator)
        .insert(Owner { faction_id });
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "lasts for another"));
    assert!(!is_visible(&app, SUPPLY_BOX));
}

/// Same as [create_app], but there's also a closed gate which needs some silica and wafers.
fn create_app_with_closed_gate() -> App {
    let goods = [(SILICA_ITEM_ID, 20), (WAFER_ITEM_ID, 5)];
    create_app_with(
        |_| {},
        |universe, _| {
            universe.sectors.add(RIGHT_SECTOR);
            let gate_pairs = &mut universe.gate_pairs;
            gate_pairs.add_closed(left(300.0, 0.0), right(-300.0, 0.0), goods);
        },
    )
}

const LEFT_GATE: &str = "Gate [0,0] -> [1,0]";

#[test]
fn closed_gates_tell_what_they_need() {
    let mut app = create_app_with_closed_gate();
    let gate = select(&mut app, LEFT_GATE);
    let id = get::<Gate>(&app, gate).id();
    for expected in ["Closed", "Required Goods", "0/20 Silica", "0/5 Wafers"] {
        assert!(is_visible(&app, expected), "{:#?}", visible_text(&app));
    }
    assert!(!is_visible(&app, "on their way"));

    give(&mut app, gate, SILICA_ITEM_ID, 20);
    app.world_mut()
        .resource_scope(|world, items: Mut<ItemManifest>| {
            let mut inventory = world.get_mut::<Inventory>(gate).unwrap();
            inventory.create_order(WAFER_ITEM_ID, TradeIntent::Buy, 3, &items);
        });
    run_ticks(&mut app, 2);
    for expected in ["20/20 Silica", "0/5 Wafers", "(+3 on their way)"] {
        assert!(is_visible(&app, expected), "{:#?}", visible_text(&app));
    }

    // It's not possible to open it yet
    click(&mut app, "Open Gate");
    assert!(take_commands(&mut app).is_empty());
    give(&mut app, gate, WAFER_ITEM_ID, 5);
    run_ticks(&mut app, 2);
    click(&mut app, "Open Gate");
    let expected = vec![PlayerCommand::OpenGate { gate: id }];
    assert_eq!(expected, take_commands(&mut app));

    app.world_mut().entity_mut(gate).remove::<ClosedGate>();
    run_ticks(&mut app, 2);
    assert!(is_visible(&app, "Open"));
    for text in [
        "Closed, so",
        "Required Goods",
        "Silica",
        "Open Gate",
        SUPPLY_BOX,
    ] {
        assert!(!is_visible(&app, text), "{:#?}", visible_text(&app));
    }
}

/// In multiplayer, commands have to get to the host and back before they are executed.
#[test]
fn gates_open_as_soon_as_the_host_has_answered() {
    let mut app = create_app_with_closed_gate();
    app.init_resource::<CommandOutbox>();
    let gate = select(&mut app, LEFT_GATE);
    give(&mut app, gate, SILICA_ITEM_ID, 20);
    give(&mut app, gate, WAFER_ITEM_ID, 5);
    run_ticks(&mut app, 2);
    click(&mut app, "Open Gate");
    click(&mut app, "Opening...");
    assert!(!is_visible(&app, "Open Gate"));

    // Something else was faster, so there's another chance
    let mut pending = app.world_mut().resource_mut::<PendingCommands>();
    pending.mark_as_executed(1);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "Open Gate"));
}

#[test]
fn players_decide_whether_their_traders_supply_a_gate() {
    let mut app = create_app_with_closed_gate();
    let gate = select(&mut app, LEFT_GATE);
    let id = get::<Gate>(&app, gate).id();
    let supply = |is_enabled| PlayerCommand::SupplyGate {
        gate: id,
        is_enabled,
    };
    click(&mut app, SUPPLY_BOX);
    assert_eq!(vec![supply(true)], take_commands(&mut app));

    // Nobody executes these commands in here
    let player = app.world().resource::<LocalPlayerFaction>().faction_id;
    let mut closed_gate = app.world_mut().get_mut::<ClosedGate>(gate).unwrap();
    closed_gate.suppliers.insert(player);
    run_ticks(&mut app, 2);
    click(&mut app, SUPPLY_BOX);
    assert_eq!(vec![supply(false)], take_commands(&mut app));

    let their_station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, their_station).faction_id;
    let sector = find_sector(&mut app, LEFT_SECTOR);
    app.world_mut()
        .entity_mut(sector)
        .insert(Owner { faction_id });
    run_ticks(&mut app, 2);
    assert!(is_visible(&app, "0/20 Silica"));
    assert!(is_visible(&app, "Only the owner of this sector"));
    assert!(!is_visible(&app, SUPPLY_BOX) && !is_visible(&app, "Open Gate"));
}

/// Players get an idea of what's worth opening, without knowing everything in advance.
#[test]
fn unexplored_gates_give_a_hint() {
    let mut app = create_app_with(
        |_| {},
        |universe, _| {
            let goods = [(SILICA_ITEM_ID, 20)];
            universe.unexplored_gates.push(UnexploredGateSaveData {
                gate: closed_gate(PersistentGateId::next(), left(300.0, 0.0), goods),
                leads_to: RIGHT_SECTOR,
                leads_to_name: "[1,0]".into(),
                leads_to_position: RIGHT_SECTOR.into(),
            });
        },
    );
    let gate = select(&mut app, LEFT_GATE);

    let hints = [
        (SectorKind::Empty, "dark and quiet"),
        (SectorKind::AsteroidField, "lots of rocks"),
        (SectorKind::StarSystem, "something bright"),
    ];
    for (kind, expected) in hints {
        let mut map = SystemState::<CurrentMap>::new(app.world_mut());
        let map = map.get(app.world()).unwrap();
        let map = map.generator();
        let mut sectors = Hex::ZERO.range(5);
        let leads_to = sectors.find(|x| map.kind_of(*x) == kind).unwrap();
        let unexplored = UnexploredGate {
            leads_to,
            leads_to_name: map.name_of(leads_to),
            leads_to_position: map.position_of(leads_to),
        };
        app.world_mut().entity_mut(gate).insert(unexplored);
        run_ticks(&mut app, 2);

        assert!(is_visible(&app, "Closed"));
        assert!(is_visible(&app, "0/20 Silica"));
        for (_, hint) in hints {
            assert_eq!(hint == expected, is_visible(&app, hint), "{kind:?}: {hint}");
        }
    }
}

#[test]
fn stations_tell_whether_they_have_power() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    assert!(!is_visible(&app, "No power"));
    let mut app = create_app_without_power();
    select(&mut app, "Our Station");
    assert!(is_visible(&app, "No power"));
}

#[test]
fn solar_panels_can_not_be_built_without_a_star() {
    let mut app = create_app();
    select(&mut app, "Our Station");
    click(&mut app, "Change Modules");
    add_module(&mut app, "Solar Panels");
    assert!(!is_visible(&app, "Solar Panels"), "There's no row for it");
    add_module(&mut app, "Wafer Production");
    find_in_row(&app, "Wafer Production", "0", 0);
}

/// V is also the shortcut to place another station.
#[test]
fn shortcuts_are_ignored_while_typing() {
    let mut app = create_app_with_new_station();
    click(&mut app, "Fancy Station");
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    assert!(!is_visible(&app, "Click on the map to place it"));

    // Clicking on something else ends the input
    click(&mut app, "New Station");
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    assert!(is_visible(&app, "Click on the map to place it"));
}

#[test]
fn damaged_ships_show_how_much_is_left() {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            universe.ships.add(
                FIGHTER_SHIP_CONFIG_ID,
                left(150.0, 0.0),
                0.0,
                "Our Fighter",
                ShipBehaviorSaveData::HoldPosition,
                player,
            );
        },
    );
    let ship = select(&mut app, "Our Fighter");
    let (hull, shield) = {
        let health = get::<Health>(&app, ship);
        (health.max_hull(), health.max_shield())
    };
    find_text(&app, &format!("{hull} / {hull}"));
    find_text(&app, &format!("{shield} / {shield}"));

    let last_hit = SimulationTimestamp::from(0);
    let health = get::<Health>(&app, ship).clone();
    let health = health.with_damage(hull - 12, 0, last_hit);
    app.world_mut().entity_mut(ship).insert(health);
    run_ticks(&mut app, 3);
    find_text(&app, &format!("{} / {hull}", hull - 12));
    find_text(&app, &format!("0 / {shield}"));

    let retreat = Retreat {
        from: position_of(&app, ship),
        next_update: SimulationTimestamp::MAX,
        is_complete_resupply: false,
    };
    app.world_mut().entity_mut(ship).insert(retreat.clone());
    run_ticks(&mut app, 3);
    assert!(is_visible(&app, "Retreating"));

    // Not everyone has a shield
    deselect(&mut app, ship);
    let civilian = select(&mut app, "Our Ship");
    app.world_mut().entity_mut(civilian).insert(retreat);
    run_ticks(&mut app, 3);
    assert!(is_visible(&app, "Fleeing"));
    assert!(!is_visible(&app, "Shield"));
}

#[test]
fn ships_drop_everything_with_a_single_click() {
    let mut app = create_app();
    let ship = select(&mut app, "Our Ship");
    click(&mut app, "Cargo");
    click(&mut app, "Drop All Cargo");
    assert!(take_commands(&mut app).is_empty());

    give(&mut app, ship, IRON_ORE_ITEM_ID, 3);
    run_ticks(&mut app, 5);
    click(&mut app, "Drop All Cargo");
    let id = get::<Ship>(&app, ship).id();
    let expected = PlayerCommand::JettisonCargo { ship: id };
    assert_eq!(vec![expected], take_commands(&mut app));

    // There's no space for it
    let station = find_by_name(&mut app, "Our Station");
    let station = TypedEntity::Station(station.into());
    app.world_mut()
        .entity_mut(ship)
        .insert(IsDocked::new(station));
    run_ticks(&mut app, 5);
    click(&mut app, "Drop All Cargo");
    assert!(take_commands(&mut app).is_empty());

    deselect(&mut app, ship);
    select(&mut app, "Their Ship");
    click(&mut app, "Cargo");
    assert!(!is_visible(&app, "Drop All Cargo"));
}

#[test]
fn wrecks_tell_what_is_left_of_them() {
    let config = MOCK_MINING_SHIP_CONFIG_ID;
    for cargo in [Vec::new(), vec![(SILICA_ITEM_ID, 3)]] {
        let mut app = create_app_with(
            |_| {},
            |universe, _| universe.add_wreck(config, left(50.0, 0.0), cargo.clone()),
        );
        let wreck = single::<Wreck>(&mut app);
        let name = app.world().get::<Name>(wreck).unwrap().to_string();
        select(&mut app, &name);
        assert!(is_visible(&app, "Parts"));
        for (item, amount) in WRECK_PARTS {
            let name = &app.world().resource::<ItemManifest>()[item].name;
            assert!(is_visible(&app, &format!("{amount}x {name}")));
        }
        assert_eq!(!cargo.is_empty(), is_visible(&app, "Silica x 3"));
        assert!(!is_visible(&app, "Sell"));
    }
}

#[test]
fn everyone_sees_what_is_inside_a_crate() {
    let content = vec![(IRON_ORE_ITEM_ID, 5), (SILICA_ITEM_ID, 0)];
    let mut app = create_app_with(
        |_| {},
        |universe, _| universe.add_cargo_crate(left(50.0, 0.0), content),
    );
    select(&mut app, "Cargo Crate");
    assert!(is_visible(&app, "Content"));
    assert!(is_visible(&app, "Iron Ore x 5"));
    assert!(!is_visible(&app, "Silica"));
    // It's not for sale, everybody just takes it
    assert!(!is_visible(&app, "Sell"));
}
