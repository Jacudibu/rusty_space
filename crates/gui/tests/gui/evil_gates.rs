//! Evil gates, which are only available through the dev tools.

use crate::*;
use common::components::{EvilGate, EvilGateBehavior, EvilGateSettings};
use common::types::persistent_entity_id::PersistentEvilGateId;
use persistence::data::EvilGateSaveData;

/// Always visible inside a universe.
pub const DEV_TOOLS: &str = "Dev tools";
const PLACE: &str = "Place Evil Gate";
const LAUNCH_INVASION: &str = "Launch invasion";
const INTERVAL: &str = "30";

/// Nobody has placed the gate, so it's already there from the beginning.
fn create_universe(evil_ships: u32) -> (App, PersistentEvilGateId) {
    let owner = PersistentFactionId::next();
    let id = PersistentEvilGateId::next();
    let mut app = create_app_with(
        |_| {},
        |universe, _| {
            universe.sectors.add(RIGHT_SECTOR);
            *universe = std::mem::take(universe).with_setup(move |app| {
                let faction = app.world_mut().spawn(Faction {
                    faction_id: owner,
                    players: Vec::new(),
                    faction_color: constants::colors::EVIL_COLOR,
                });
                let faction = faction.id().into();
                let mut ids = app.world_mut().resource_mut::<FactionIdMap>();
                ids.insert(owner, faction);
            });
            universe.evil_gates.push(EvilGateSaveData {
                id,
                owner,
                position: right(0.0, 0.0),
                orbit: None,
                settings: EvilGateSettings::default(),
                last_spawn: SimulationTimestamp::MIN,
                raiders: None,
            });
            for i in 0..evil_ships {
                universe.ships.add(
                    FIGHTER_SHIP_CONFIG_ID,
                    right(100.0, 50.0 * i as f32),
                    0.0,
                    format!("Evil Fighter {i}"),
                    ShipBehaviorSaveData::Guard,
                    owner,
                );
            }
        },
    );
    select(&mut app, "Evil Gate");
    (app, id)
}

fn construction_mode(app: &App) -> &ConstructionMode {
    app.world().resource::<State<ConstructionMode>>().get()
}

#[test]
fn dev_tools_contain_the_button_for_a_new_gate() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    let position = find_text(&app, DEV_TOOLS);
    assert!(position.right() > 1500.0 && position.bottom() < 100.0);
    assert!(!is_visible(&app, PLACE));
    // Clicking on it again is another way to cancel it
    for expected in [ConstructionMode::EvilGate, ConstructionMode::Off] {
        click(&mut app, DEV_TOOLS);
        click(&mut app, PLACE);
        assert_eq!(&expected, construction_mode(&app));
        let is_active = expected == ConstructionMode::EvilGate;
        assert_eq!(is_active, is_visible(&app, "New Evil Gate"));
    }
}

#[test]
fn nobody_needs_dev_tools_in_the_main_menu() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    leave_universe(&mut app);
    assert!(!is_visible(&app, DEV_TOOLS));
}

#[test]
fn behavior_can_be_changed() {
    let (mut app, gate) = create_universe(0);
    click(&mut app, "Attack player sectors");
    let settings = EvilGateSettings {
        behavior: EvilGateBehavior::Attack,
        ..Default::default()
    };
    let expected = PlayerCommand::ChangeEvilGate { gate, settings };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn interval_can_be_changed() {
    let (mut app, gate) = create_universe(0);
    // There's only a single command, no matter how many digits somebody types
    click(&mut app, INTERVAL);
    let modifiers = egui::Modifiers::COMMAND;
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    send_event(&mut app, key(egui::Key::A, modifiers));
    app.update();
    for digit in ["1", "2"] {
        send_event(&mut app, egui::Event::Text(digit.into()));
        app.update();
    }
    assert!(take_commands(&mut app).is_empty());
    send_event(&mut app, key(egui::Key::Enter, Default::default()));
    run_ticks(&mut app, 5);

    let settings = EvilGateSettings {
        spawn_interval: 12,
        ..Default::default()
    };
    let expected = PlayerCommand::ChangeEvilGate { gate, settings };
    assert_eq!(vec![expected], take_commands(&mut app));
}

/// In multiplayer, it takes a while until something has changed.
#[test]
fn changes_are_visible_before_they_happen() {
    let (mut app, _) = create_universe(0);
    app.insert_resource(CommandOutbox::default());
    let position = find_text(&app, INTERVAL).center();
    move_mouse(&mut app, position);
    press_mouse_button(&mut app, position, true);
    for i in 1..=5 {
        move_mouse(&mut app, position + egui::vec2(i as f32 * 20.0, 0.0));
    }
    press_mouse_button(&mut app, position + egui::vec2(100.0, 0.0), false);
    run_ticks(&mut app, 5);
    assert!(find_all(&app, INTERVAL).is_empty());
    let entity = find_by_name(&mut app, "Evil Gate");
    let settings = get::<EvilGate>(&app, entity).settings;
    assert_eq!(EvilGateSettings::default(), settings);
}

#[test]
fn invasions_need_ships() {
    let (mut app, _) = create_universe(0);
    assert!(is_visible(&app, "Evil ships in this sector: 0"));
    click(&mut app, LAUNCH_INVASION);
    assert!(take_commands(&mut app).is_empty());

    let (mut app, gate) = create_universe(3);
    assert!(is_visible(&app, "Evil ships in this sector: 3"));
    click(&mut app, LAUNCH_INVASION);
    let expected = PlayerCommand::LaunchInvasion { gate };
    assert_eq!(vec![expected], take_commands(&mut app));
}
