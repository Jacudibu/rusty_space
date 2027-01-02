//! The list of all fleets, the window of the selected one, and everything else that's about them.

use crate::*;
use bevy::platform::collections::HashSet;
use common::commands::TaskInsertionMode;
use common::components::shipyard::{OngoingShipConstructionOrder, Shipyard, ShipyardModule};
use common::session_data::{FleetId, FleetOrder, FleetSupplies, Fleets, Wars};
use common::types::behavior_builder::BehaviorBuilder;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentShipId;
use game_data::AMMUNITION_ITEM_ID;
use player_input::{ContextMenu, InSelectedFleet, OpenedContextMenu, SelectedFleet};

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

pub fn add_fleet(app: &mut App, name: &str) -> FleetId {
    let owner = app.world().resource::<LocalPlayerFaction>().faction_id;
    app.world_mut()
        .resource_scope(|world, mut fleets: Mut<Fleets>| {
            let mut next_ids = world.resource_mut::<NextPersistentIds>();
            fleets.create(owner, name.to_string(), &mut next_ids)
        })
}

pub fn join(app: &mut App, ship: Entity, fleet: FleetId) {
    let mut commands = app.world_mut().commands();
    let builder = BehaviorBuilder::Fleet {
        fleet,
        is_with_fleet: true,
        is_replacement: false,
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
    assert!(is_visible(&app, "No ships in the fleet reserve"));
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
        order: order(left(10.0, 20.0)),
        insertion_mode: TaskInsertionMode::Append,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    // Once in the list, and once in the window of the fleet
    assert_eq!(2, find_all(&app, description).len());

    click(&mut app, "Stop");
    let expected = PlayerCommand::StopFleet { fleet };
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
        order: FleetOrder::Escort(id_of(&mut app, "Their Ship")),
        insertion_mode: TaskInsertionMode::Append,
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

#[rstest]
#[case::ship("Their Ship")]
#[case::station("Their Station")]
fn enemies_can_be_attacked(#[case] name: &str) {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    open_menu(&mut app, left(100.0, -100.0), Some(name));
    assert!(!is_visible(&app, "Attack Target"));

    let target = find_by_name(&mut app, name);
    let them = get::<Owner>(&app, target).faction_id;
    let us = app.world().resource::<LocalPlayerFaction>().faction_id;
    app.world_mut().resource_mut::<Wars>().start(us, them);
    open_menu(&mut app, left(100.0, -100.0), Some(name));
    click(&mut app, "Attack Target");
    let id = match app.world().get::<Ship>(target) {
        Some(ship) => ship.id().into(),
        None => get::<Station>(&app, target).id.into(),
    };
    let expected = PlayerCommand::GiveFleetOrder {
        fleet,
        order: FleetOrder::Attack(id),
        insertion_mode: TaskInsertionMode::Append,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(is_visible(&app, &format!("Attacking {name}")));
}

#[test]
fn orders_are_queued() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let position = left(10.0, 20.0);
    open_menu(&mut app, position.clone(), None);
    assert!(!is_visible(&app, "Hold Ctrl to do this first"));
    click(&mut app, "Move There");
    for order in ["Clear Sector", "Defend Sector"] {
        open_menu(&mut app, position.clone(), None);
        assert!(is_visible(&app, "Hold Ctrl to do this first"));
        click(&mut app, order);
    }
    assert_eq!(3, take_commands(&mut app).len());
    for text in [
        "Moving to [0,0]",
        "1. Clear [0,0]",
        "2. Defend [0,0]",
        "Moving to [0,0] (+2)",
    ] {
        assert!(is_visible(&app, text), "{text}");
    }

    // The first one is the current order, which has a button on its own
    let cancel = find_all(&app, "x").into_iter();
    let cancel = cancel.min_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    click_at(&mut app, cancel.center());
    let expected = PlayerCommand::CancelFleetOrder { fleet, order: 1 };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(is_visible(&app, "1. Defend [0,0]"));

    change_key(
        &mut app,
        KeyCode::ControlLeft,
        Key::Control,
        ButtonState::Pressed,
    );
    open_menu(&mut app, position.clone(), None);
    assert!(is_visible(&app, "This will be done first"));
    click(&mut app, "Clear Sector");
    let expected = PlayerCommand::GiveFleetOrder {
        fleet,
        order: FleetOrder::Clear(position),
        insertion_mode: TaskInsertionMode::Prepend,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    for text in ["Clearing [0,0]", "1. Move to [0,0]", "2. Defend [0,0]"] {
        assert!(is_visible(&app, text), "{text}");
    }
}

#[test]
fn whoever_needs_supplies_gets_them() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let button = "Resupply and Repair All Ships";
    for name in &FIGHTERS[..2] {
        let ship = find_by_name(&mut app, name);
        give(&mut app, ship, AMMUNITION_ITEM_ID, 1_000);
    }
    run_ticks(&mut app, 3);
    // Everyone is fine
    click(&mut app, button);
    assert!(take_commands(&mut app).is_empty());

    let ship = find_by_name(&mut app, FIGHTERS[0]);
    let health = get::<Health>(&app, ship).clone();
    let hull = health.max_hull() - 1;
    let health = health.with_damage(hull, 0, SimulationTimestamp::from(1));
    app.world_mut().entity_mut(ship).insert(health);
    run_ticks(&mut app, 3);
    click(&mut app, button);
    let expected = PlayerCommand::ResupplyFleet { fleet };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert_eq!(
        2,
        find_all(&app, "Waiting for repairs and ammunition").len()
    );
    // They're already on their way
    click(&mut app, button);
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn the_retreat_limit_can_be_changed() {
    let (mut app, fleet) = create_universe();
    select_fleet(&mut app, "Vanguard");
    let mut supplies = FleetSupplies::default();
    for (button, limits) in [("+", vec![40, 50, 60, 70, 80, 90]), ("-", vec![80, 70])] {
        for limit in limits {
            click(&mut app, button);
            supplies.retreat_below = limit;
            let expected = PlayerCommand::ChangeFleetSupplies { fleet, supplies };
            assert_eq!(vec![expected], take_commands(&mut app));
            assert!(is_visible(&app, &format!("Retreat below {limit} % hull")));
        }
    }
    for _ in 0..2 {
        click(&mut app, "+");
    }
    take_commands(&mut app);
    click(&mut app, "+");
    assert!(take_commands(&mut app).is_empty());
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

/// Opens the editor of a fleet.
fn edit_fleet(app: &mut App, name: &str) {
    select_fleet(app, name);
    click(app, "Edit Fleet");
}

/// The window is in the center of the screen, everything else is close to its edges.
fn is_in_editor(rect: &egui::Rect) -> bool {
    (3_000.0..7_000.0).contains(&rect.left())
}

/// There might be something with the same name in the window of the fleet.
fn click_in_editor(app: &mut App, text: &str) {
    let all = find_all(app, text);
    let button = all.iter().find(|x| is_in_editor(x)).unwrap();
    click_at(app, button.center());
}

fn plan(app: &mut App, fleet: FleetId, fighters: u32) {
    let mut fleets = app.world_mut().resource_mut::<Fleets>();
    let fleet = fleets.get_mut(fleet).unwrap();
    fleet.set_wanted_ships([(FIGHTER_SHIP_CONFIG_ID.id, fighters)]);
}

#[test]
fn fleets_can_be_disbanded() {
    let (mut app, fleet) = create_universe();
    edit_fleet(&mut app, "Vanguard");
    click(&mut app, "Disband");
    click(&mut app, "Keep it");
    click(&mut app, "Disband");
    assert!(take_commands(&mut app).is_empty());
    click(&mut app, "Really disband?");
    let expected = PlayerCommand::DisbandFleet { fleet };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(!is_visible(&app, "Vanguard"));
    assert!(!is_visible(&app, "Really disband?"));
    assert!(is_visible(&app, "There aren't any fleets."));

    app.world_mut().resource_mut::<Fleets>().disband(fleet);
    run_ticks(&mut app, 2);
    assert_eq!(None, selected_fleet(&app));
}

#[test]
fn fleets_can_be_renamed() {
    let (mut app, fleet) = create_universe();
    edit_fleet(&mut app, "Vanguard");
    let names = find_all(&app, "Vanguard");
    let name = names.iter().find(|x| is_in_editor(x)).unwrap();
    click_at(&mut app, name.right_center() - egui::vec2(1.0, 0.0));
    send_event(&mut app, egui::Event::Text("s".to_string()));
    run_ticks(&mut app, 3);
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Apply");
    let expected = PlayerCommand::RenameFleet {
        fleet,
        name: "Vanguards".to_string(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    // Nothing is left to be applied
    click(&mut app, "Apply");
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn players_decide_what_a_fleet_consists_of() {
    let (mut app, fleet) = create_universe();
    // Nobody is spare without a plan
    edit_fleet(&mut app, "Vanguard");
    assert!(!is_visible(&app, "2 spare"));
    for _ in 0..3 {
        click_in_editor(&mut app, "+");
    }
    assert!(is_visible(&app, "1 missing"));
    assert!(is_visible(&app, "1 missing ship"));
    assert!(
        is_visible(&app, "0 of 0 shipyards") || is_visible(&app, "No shipyard supplies fleets.")
    );
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Discard");
    assert!(!is_visible(&app, "1 missing"));
    click_in_editor(&mut app, "+");
    assert!(is_visible(&app, "1 spare ship"));
    click(&mut app, "Apply");
    let expected = PlayerCommand::PlanFleet {
        fleet,
        ships: [(FIGHTER_SHIP_CONFIG_ID.id, 1)].into(),
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    // It's still pending, but the list knows about it already
    assert!(is_visible(&app, "2 / 1 ships"));
}

#[test]
fn everybody_sees_what_is_missing() {
    let (mut app, fleet) = create_universe();
    plan(&mut app, fleet, 5);
    let ship = find_by_name(&mut app, "Fighter 2");
    let mut commands = app.world_mut().commands();
    let now = SimulationTimestamp::MIN;
    BehaviorBuilder::FleetReserve.build_and_replace_component(commands.entity(ship), now);
    app.world_mut().flush();

    select_fleet(&mut app, "Vanguard");
    assert!(is_visible(&app, "2 / 5 ships"));
    assert!(is_visible(&app, "1 ship in the fleet reserve"));
    assert!(is_visible(
        &app,
        "3 missing, but no shipyard supplies fleets"
    ));

    click(&mut app, "Request missing ships");
    let supplies = FleetSupplies {
        is_requesting_ships: false,
        ..Default::default()
    };
    let expected = PlayerCommand::ChangeFleetSupplies { fleet, supplies };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(is_visible(&app, "Waiting for orders, requests no ships"));
    let text = "3 missing, but the fleet doesn't request any";
    assert!(is_visible(&app, text));
    click(&mut app, "Request missing ships");

    click(&mut app, "Edit Fleet");
    assert!(is_visible(&app, "3 missing ships"));
    let text = "1 is in the reserve or spare elsewhere, and can join.";
    assert!(is_visible(&app, text));
    let buttons = find_all(&app, "❌");
    let button = buttons.iter().find(|x| is_in_editor(x)).unwrap();
    click_at(&mut app, button.center());
    assert!(!is_visible(&app, "3 missing ships"));
}

#[test]
fn shipyards_show_what_fleets_need() {
    let (mut app, fleet) = create_universe();
    plan(&mut app, fleet, 5);
    let station = select(&mut app, "Our Station");
    let id = get::<Station>(&app, station).id();
    let mut shipyard = Shipyard::default();
    let module = ShipyardModule {
        amount: 1,
        active: vec![OngoingShipConstructionOrder {
            ship_config: FIGHTER_SHIP_CONFIG_ID,
            fleet: Some(fleet),
            finished_at: SimulationTimestamp::MAX,
        }],
    };
    shipyard.modules.insert(SHIPYARD_MODULE_T0_ID, module);
    app.world_mut().entity_mut(station).insert(shipyard);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "1 in progress"));
    click(&mut app, "Ship Construction");
    let text = visible_text(&app);
    let in_progress = text.iter().filter(|x| x.ends_with(" for Vanguard"));
    assert_eq!(2, in_progress.count(), "One of them is just a request");
    let is_requested = |app: &App| {
        let text = visible_text(app);
        text.iter()
            .any(|x| x.starts_with("2 x ") && x.ends_with(" for Vanguard"))
    };
    assert!(is_requested(&app));

    click(&mut app, "Supply fleets with ships");
    let expected = PlayerCommand::SupplyFleets {
        station: id,
        is_enabled: false,
    };
    assert_eq!(vec![expected], take_commands(&mut app));
    assert!(!is_requested(&app));
}
