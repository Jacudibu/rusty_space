//! The list of all fleets, the window of the selected one, and everything else that's about them.

use crate::*;
use bevy::ecs::system::RunSystemOnce;
use bevy::platform::collections::HashSet;
use common::session_data::{FleetId, FleetOrder, FleetSupplies, Fleets, Wars};
use common::types::behavior_builder::BehaviorBuilder;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentShipId;
use player_input::{ContextMenu, InSelectedFleet, OpenedContextMenu, SelectedFleet, Selection};

const FIGHTERS: [&str; 3] = ["Fighter 0", "Fighter 1", "Fighter 2"];
const OPEN: &str = "Fleets (G)";
const NEW_FLEET: &str = "New Fleet";

/// Three of our fighters are waiting for orders. The first two are part of a fleet called "Vanguard".
/// Nothing executes commands in here, so the game is paused to keep all of them pending.
fn create_universe() -> (App, FleetId) {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            for (i, name) in FIGHTERS.into_iter().enumerate() {
                let position = left(200.0, 50.0 * i as f32);
                let behavior = ShipBehaviorSaveData::HoldPosition;
                let ships = &mut universe.ships;
                ships.add(
                    FIGHTER_SHIP_CONFIG_ID,
                    position,
                    0.0,
                    name,
                    behavior,
                    player,
                );
            }
        },
    );
    let fleet = add_fleet(&mut app, "Vanguard");
    for name in &FIGHTERS[..2] {
        let ship = find_by_name(&mut app, name);
        join(&mut app, ship, fleet);
    }
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);
    (app, fleet)
}

fn add_fleet(app: &mut App, name: &str) -> FleetId {
    let owner = app.world().resource::<LocalPlayerFaction>().faction_id;
    app.world_mut()
        .resource_scope(|world, mut fleets: Mut<Fleets>| {
            let mut next_ids = world.resource_mut::<NextPersistentIds>();
            fleets.create(owner, name.to_string(), &mut next_ids)
        })
}

fn join(app: &mut App, ship: Entity, fleet: FleetId) {
    let mut commands = app.world_mut().commands();
    let builder = BehaviorBuilder::Fleet {
        fleet,
        is_with_fleet: true,
    };
    let now = SimulationTimestamp::MIN;
    builder.build_and_replace_component(commands.entity(ship), now);
    app.world_mut().flush();
}

fn id_of(app: &mut App, ship: &str) -> PersistentShipId {
    let ship = find_by_name(app, ship);
    get::<Ship>(app, ship).id()
}

fn selected_fleet(app: &App) -> Option<FleetId> {
    app.world().resource::<SelectedFleet>().get()
}

/// Selects the fleet by clicking on it.
fn select_fleet(app: &mut App, name: &str) {
    click(app, OPEN);
    click(app, name);
}

fn open_menu(app: &mut App, position: LocalHexPosition, target: Option<&str>) {
    let menu = OpenedContextMenu {
        screen_position: Vec2::new(800.0, 300.0),
        position: Some(position),
        target: target.map(|x| find_by_name(app, x)),
        waypoints: HashSet::default(),
    };
    app.world_mut().resource_mut::<ContextMenu>().open(menu);
    run_ticks(app, 5);
}

#[test]
fn a_click_selects_the_entire_fleet() {
    let (mut app, fleet) = create_universe();
    let station = select(&mut app, "Our Station");
    click(&mut app, OPEN);
    assert!(is_visible(&app, "1 warship without a fleet"));
    assert!(is_visible(&app, "Hull 100 %"));

    click(&mut app, "Vanguard");
    assert_eq!(Some(fleet), selected_fleet(&app));
    let is_marked = |app: &App, x: Entity| app.world().entity(x).contains::<InSelectedFleet>();
    let ships = FIGHTERS.map(|x| find_by_name(&mut app, x));
    assert_eq!([true, true, false], ships.map(|x| is_marked(&app, x)));
    assert!(!app.world().entity(station).contains::<EntityIsSelected>());
    for text in ["2 x ", "Hull: 100 %", "Waiting for orders"] {
        assert!(is_visible(&app, text), "{text}");
    }

    // Selecting a ship of the fleet replaces the fleet, and there's also a way back
    click(&mut app, "All Ships");
    let ship = visible_text(&app)
        .into_iter()
        .find(|x| x.starts_with("Fighter 1"))
        .unwrap()
        .to_string();
    click(&mut app, &ship);
    assert_eq!(None, selected_fleet(&app));
    assert!(is_visible(&app, "Fleet: Vanguard"));
    assert!(!ships.iter().any(|x| is_marked(&app, *x)));
    click(&mut app, "Select Fleet");
    assert_eq!(Some(fleet), selected_fleet(&app));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn fleets_of_others_are_not_listed() {
    let (mut app, _) = create_universe();
    let owner = PersistentFactionId::next();
    app.world_mut()
        .resource_scope(|world, mut fleets: Mut<Fleets>| {
            let mut next_ids = world.resource_mut::<NextPersistentIds>();
            let _ = fleets.create(owner, "Raiders".to_string(), &mut next_ids);
        });
    click(&mut app, OPEN);
    assert!(is_visible(&app, "Vanguard"));
    assert!(!is_visible(&app, "Raiders"));
}

#[rstest]
#[case::move_there("Move There", FleetOrder::Move, "Moving to [0,0]")]
#[case::clear("Clear Sector", FleetOrder::Clear, "Clearing [0,0]")]
#[case::defend("Defend Sector", FleetOrder::Defend, "Defending [0,0]")]
fn a_right_click_commands_the_fleet(
    #[case] entry: &str,
    #[case] order: fn(LocalHexPosition) -> FleetOrder,
    #[case] description: &str,
) {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    open_menu(&mut app, left(10.0, 20.0), None);
    assert!(!is_visible(&app, "Escort Ship"));
    click(&mut app, entry);
    let expected = PlayerCommand::GiveFleetOrder {
        fleet,
        order: Some(order(left(10.0, 20.0))),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    // Once in the list, and once in the window of the fleet
    assert_eq!(2, find_all(&app, description).len());

    click(&mut app, "Stop");
    let expected = PlayerCommand::GiveFleetOrder { fleet, order: None };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert_eq!(2, find_all(&app, "Waiting for orders").len());
}

#[test]
fn nobody_escorts_an_enemy() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    open_menu(&mut app, left(100.0, -100.0), Some("Their Ship"));
    click(&mut app, "Escort Ship");
    let expected = PlayerCommand::GiveFleetOrder {
        fleet,
        order: Some(FleetOrder::Escort(id_of(&mut app, "Their Ship"))),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(is_visible(&app, "Escorting Their Ship"));

    let ship = find_by_name(&mut app, "Their Ship");
    let them = get::<Owner>(&app, ship).faction_id;
    let us = app.world().resource::<LocalPlayerFaction>().faction_id;
    app.world_mut().resource_mut::<Wars>().start(us, them);
    open_menu(&mut app, left(100.0, -100.0), Some("Their Ship"));
    assert!(is_visible(&app, "Clear Sector"));
    assert!(!is_visible(&app, "Escort Ship"));
}

#[test]
fn some_sectors_are_out_of_reach() {
    let (mut app, _) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let nowhere = LocalHexPosition::new(Hex::new(20, 20), Vec2::ZERO);
    open_menu(&mut app, nowhere, None);
    assert!(is_visible(&app, "There's no way to get there"));
    assert!(!is_visible(&app, "Move There"));
}

#[test]
fn supplies_can_be_turned_off() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let mut supplies = FleetSupplies::default();
    click(&mut app, "Leave to reload ammunition");
    supplies.is_reloading = false;
    let expected = PlayerCommand::ChangeFleetSupplies { fleet, supplies };
    assert_eq!(vec![expected], take_commands(&mut app));
    // The first one is still pending, but nobody forgets about it
    click(&mut app, "Retreat below 30 % hull");
    supplies.is_retreating = false;
    let expected = PlayerCommand::ChangeFleetSupplies { fleet, supplies };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn selected_warships_join_a_new_fleet() {
    let (mut app, _) = create_universe();
    click(&mut app, OPEN);
    for name in ["Our Ship", "Their Ship", "Fighter 2", "Fighter 1"] {
        select(&mut app, name);
    }
    // There's one button in the list, and none of the others is visible yet
    click(&mut app, NEW_FLEET);
    let name = "Fleet 1".to_string();
    let ships = ["Fighter 1", "Fighter 2"].map(|x| id_of(&mut app, x));
    let expected = PlayerCommand::CreateFleet {
        name: name.clone(),
        ships: ships.to_vec(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert_eq!(None, selected_fleet(&app));

    // It's selected as soon as it exists
    let fleet = add_fleet(&mut app, &name);
    set_paused(&mut app, false);
    run_ticks(&mut app, 5);
    assert_eq!(Some(fleet), selected_fleet(&app));
    click(&mut app, NEW_FLEET);
    let expected = PlayerCommand::CreateFleet {
        name: "Fleet 2".to_string(),
        ships: Vec::new(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn many_ships_join_and_leave_at_once() {
    let (mut app, fleet) = create_universe();
    for name in ["Our Ship", "Fighter 2", "Fighter 1"] {
        select(&mut app, name);
    }
    click(&mut app, "Join Fleet (2 warships)");
    click(&mut app, "Vanguard");
    let ships = ["Fighter 1", "Fighter 2"].map(|x| id_of(&mut app, x));
    let expected = PlayerCommand::JoinFleet {
        fleet,
        ships: ships.to_vec(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));

    click(&mut app, "Join Fleet (2 warships)");
    click(&mut app, "Leave Fleet");
    let ship = find_by_name(&mut app, "Fighter 1");
    let expected = change_role(&app, ship, ShipRole::HoldPosition, true);
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn a_single_ship_joins_with_its_role() {
    let (mut app, fleet) = create_universe();
    let ship = select(&mut app, "Fighter 2");
    click(&mut app, "Hold Position");
    click(&mut app, "Fleet: Vanguard");
    let expected = change_role(&app, ship, ShipRole::Fleet(fleet), false);
    assert_eq!(vec![expected], take_commands(&mut app));
    deselect(&mut app, ship);

    // Nobody needs traders over there
    select(&mut app, "Our Ship");
    click(&mut app, "Hold Position");
    assert!(is_visible(&app, "Trade"));
    assert!(!is_visible(&app, "Fleet: Vanguard"));
}

#[test]
fn fleets_can_be_disbanded() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    click(&mut app, "Disband");
    assert!(take_commands(&mut app).is_empty());
    click(&mut app, "Disband this fleet");
    let expected = PlayerCommand::DisbandFleet { fleet };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(!is_visible(&app, "Vanguard"));
    assert!(is_visible(&app, "There aren't any fleets."));

    app.world_mut().resource_mut::<Fleets>().disband(fleet);
    run_ticks(&mut app, 2);
    assert_eq!(None, selected_fleet(&app));
}

/// Same as a click on empty space.
fn clear_selection(app: &mut App) {
    let clear = |mut selection: Selection| selection.clear();
    app.world_mut().run_system_once(clear).unwrap();
}

#[rstest]
#[case::enter(|app: &mut App| press_key(app, KeyCode::Enter, Key::Enter))]
#[case::click_somewhere_else(clear_selection)]
fn fleets_can_be_renamed(#[case] finish: fn(&mut App)) {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let name = find_all(&app, "Vanguard");
    let name = name.iter().min_by(|a, b| a.left().total_cmp(&b.left()));
    let end = name.unwrap().right_center();
    click_at(&mut app, end - egui::vec2(1.0, 0.0));
    send_event(&mut app, egui::Event::Text("s".to_string()));
    run_ticks(&mut app, 3);
    assert!(take_commands(&mut app).is_empty());

    finish(&mut app);
    run_ticks(&mut app, 3);
    let expected = PlayerCommand::RenameFleet {
        fleet,
        name: "Vanguards".to_string(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    // It's still in the list
    assert!(is_visible(&app, "Vanguards"));
}
