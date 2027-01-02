//! Lists of everything that's selected, and of all ships that are docked or waiting somewhere.

use super::*;
use bevy::prelude::{With, World};
use common::components::DockingBay;
use common::components::interaction_queue::InteractionQueue;
use common::components::ship_velocity::ShipVelocity;

/// More than what fits on the screen. It's 10,000 pixels high, because there is no window.
const AMOUNT: usize = 1_500;
const DOCKING_BAY: &str = "Docking Bay";

/// There are additional ships called "Ship 0", "Ship 1" and so on.
fn create_app_with_ships(amount: usize) -> App {
    create_app_with(
        |_| {},
        |universe, player| {
            for index in 0..amount {
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    left(100.0, 200.0),
                    0.0,
                    format!("Ship {index}"),
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    )
}

/// All ships of `create_app`, inside of our station.
fn create_app_with_docked_ships() -> App {
    let mut app = create_app();
    let station = find_by_name(&mut app, "Our Station");
    for name in ["Our Ship", "Their Ship"] {
        let ship = find_by_name(&mut app, name);
        let mut bay = app.world_mut().get_mut::<DockingBay>(station).unwrap();
        bay.restore_docked_ship(ship.into());
    }
    select(&mut app, "Our Station");
    click(&mut app, DOCKING_BAY);
    app
}

fn select_everything_called(app: &mut App, prefix: &str) {
    let world = app.world_mut();
    let entities: Vec<_> = world
        .query_filtered::<(Entity, &Name), With<Ship>>()
        .iter(world)
        .filter(|(_, name)| name.starts_with(prefix))
        .map(|(entity, _)| entity)
        .collect();
    for entity in entities {
        world.entity_mut(entity).insert(EntityIsSelected {});
    }
    run_ticks(app, 5);
}

/// The names of everything that's selected.
fn selection(app: &mut App) -> Vec<String> {
    fn names(world: &mut World) -> Vec<String> {
        let mut query = world.query_filtered::<&Name, With<EntityIsSelected>>();
        query.iter(world).map(|x| x.to_string()).collect()
    }
    let mut result = names(app.world_mut());
    result.sort();
    result
}

/// The names inside of all visible rows, starting at the top.
fn visible_rows(app: &App) -> Vec<&str> {
    let visible_text = app.world().resource::<VisibleText>();
    let mut rows: Vec<_> = (visible_text.0.iter())
        .filter_map(|(text, position)| {
            // All of them look like "Our Ship (12v0)"
            let (name, id) = text.rsplit_once(" (")?;
            let is_id = id.starts_with(|x: char| x.is_ascii_digit()) && id.contains('v');
            is_id.then_some((name, position.top()))
        })
        .collect();
    rows.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    rows.into_iter().map(|(name, _)| name).collect()
}

fn find_row(app: &App, name: &str) -> egui::Rect {
    let visible_text = app.world().resource::<VisibleText>();
    let row = (visible_text.0.iter()).find(|(x, _)| x.starts_with(&format!("{name} (")));
    row.unwrap_or_else(|| panic!("{name} isn't visible: {:#?}", visible_rows(app)))
        .1
}

#[test]
fn players_scroll_through_long_lists() {
    let mut app = create_app_with_ships(AMOUNT);
    select_everything_called(&mut app, "Ship ");
    let rows = visible_rows(&app);
    let expected: Vec<_> = (0..rows.len()).map(|x| format!("Ship {x}")).collect();
    assert!((400..500).contains(&rows.len()), "{}", rows.len());
    assert_eq!(expected, rows);

    let position = find_row(&app, "Ship 10").center();
    scroll(&mut app, position, 1e6);
    let rows = visible_rows(&app);
    let expected: Vec<_> = (AMOUNT - rows.len()..AMOUNT)
        .map(|x| format!("Ship {x}"))
        .collect();
    assert!((400..500).contains(&rows.len()), "{}", rows.len());
    assert_eq!(expected, rows);

    let position = find_row(&app, "Ship 1490").center();
    click_at(&mut app, position);
    assert_eq!(["Ship 1490"], *selection(&mut app));
}

#[test]
fn a_new_list_starts_at_the_top() {
    let mut app = create_app_with_ships(AMOUNT);
    select_everything_called(&mut app, "Ship ");
    let position = find_row(&app, "Ship 10").center();
    scroll(&mut app, position, 1e6);

    click_at(&mut app, position);
    assert_eq!(1, selection(&mut app).len());
    assert!(visible_rows(&app).is_empty());

    select_everything_called(&mut app, "Ship ");
    assert_eq!("Ship 0", visible_rows(&app)[0]);
}

#[test]
fn a_click_selects_only_that_ship() {
    let mut app = create_app();
    for name in ["Our Ship", "Their Ship", "Our Station"] {
        select(&mut app, name);
    }
    assert!(!is_visible(&app, "Stats"));

    // The entire row can be clicked, not just the text
    let row = find_row(&app, "Their Ship");
    click_at(&mut app, row.right_center() + egui::vec2(100.0, 0.0));
    assert_eq!(["Their Ship"], *selection(&mut app));
    assert!(is_visible(&app, "Stats"));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn docked_ships_can_be_selected() {
    let mut app = create_app_with_docked_ships();
    assert_eq!(["Our Ship", "Their Ship"], *visible_rows(&app));

    let position = find_row(&app, "Their Ship").center();
    click_at(&mut app, position);
    assert_eq!(["Their Ship"], *selection(&mut app));
}

#[test]
fn a_long_list_of_docked_ships_stays_inside_of_the_window() {
    let mut app = create_app_with_ships(AMOUNT);
    let station = find_by_name(&mut app, "Our Station");
    for index in 0..AMOUNT {
        let ship = find_by_name(&mut app, &format!("Ship {index}"));
        let mut bay = app.world_mut().get_mut::<DockingBay>(station).unwrap();
        bay.restore_docked_ship(ship.into());
    }
    select(&mut app, "Our Station");
    click(&mut app, DOCKING_BAY);
    let rows = visible_rows(&app);
    assert!((200..300).contains(&rows.len()), "{}", rows.len());
    assert_eq!("Ship 0", rows[0]);

    let button = find_all(&app, "Goods");
    let position = find_row(&app, "Ship 10").center();
    scroll(&mut app, position, 1e6);
    let rows = visible_rows(&app);
    assert_eq!(Some(&"Ship 1499"), rows.last());
    assert_eq!(button, find_all(&app, "Goods"), "The left column stays");
}

/// Ships dock and undock all the time, and nobody is able to click on anything if the window jumps around.
#[test]
fn the_window_keeps_its_width_without_docked_ships() {
    let mut app = create_app_with_docked_ships();
    let width_of_window = |app: &mut App| {
        let y = find_text(app, "Our Station").center().y;
        let is_window = |x: &f32| {
            move_mouse(app, egui::pos2(*x, y));
            run_ticks(app, 2);
            let state = app.world().resource::<State<MouseCursorOverUiState>>();
            state.get() == &MouseCursorOverUiState::OverUI
        };
        (0..1_000)
            .step_by(10)
            .map(|x| x as f32)
            .take_while(is_window)
            .count()
            * 10
    };
    let width = width_of_window(&mut app);
    assert!(width > 200, "{width}");

    let station = find_by_name(&mut app, "Our Station");
    let bay = DockingBay::new(10, 1);
    app.world_mut().entity_mut(station).insert(bay);
    run_ticks(&mut app, 5);
    assert!(visible_rows(&app).is_empty());
    assert_eq!(width, width_of_window(&mut app));
}

/// There's nothing left that could be selected.
#[test]
fn destroyed_ships_are_ignored() {
    let mut app = create_app_with_docked_ships();
    let ship = find_by_name(&mut app, "Our Ship");
    app.world_mut().entity_mut(ship).despawn();
    run_ticks(&mut app, 2);

    click(&mut app, "[Destroyed]");
    assert_eq!(["Our Station"], *selection(&mut app));
}

/// Bevy moves an entity somewhere else whenever its components change, which also changes the order of queries.
#[test]
fn rows_stay_in_place_if_a_ship_changes() {
    let mut app = create_app_with_ships(5);
    select_everything_called(&mut app, "Ship ");
    let rows: Vec<_> = visible_rows(&app).into_iter().map(String::from).collect();

    let ship = find_by_name(&mut app, "Ship 1");
    let velocity = app.world_mut().entity_mut(ship).take::<ShipVelocity>();
    app.update();
    assert_eq!(rows, visible_rows(&app));
    app.world_mut().entity_mut(ship).insert(velocity.unwrap());
    app.update();
    assert_eq!(rows, visible_rows(&app));
}

/// Somebody else might take the place of the ship in between pressing the mouse button and releasing it.
#[test]
fn clicks_belong_to_the_ship_and_not_to_the_row() {
    let mut app = create_app_with_ships(3);
    for name in ["Our Station", "Ship 0", "Ship 1"] {
        select(&mut app, name);
    }
    let position = find_row(&app, "Ship 0").center();
    move_mouse(&mut app, position);
    press_mouse_button(&mut app, position, true);

    let station = find_by_name(&mut app, "Our Station");
    app.world_mut()
        .entity_mut(station)
        .remove::<EntityIsSelected>();
    select(&mut app, "Ship 2");
    assert!(find_row(&app, "Ship 1").contains(position));

    press_mouse_button(&mut app, position, false);
    run_ticks(&mut app, 5);
    assert_eq!(["Ship 0"], *selection(&mut app));
}

/// There are additional ships called "Ship 0", "Ship 1" and so on. The numbers tell who's in the queue of a planet called "Jupiter".
fn create_app_with_interaction_queue(interacting: &[usize], waiting: &[usize]) -> App {
    let mut app = create_app_with(
        |_| {},
        |universe, player| {
            let kind = CelestialKindSaveData::GasGiant {
                resources: Vec::new(),
            };
            let mut planet = SectorCelestialBuilder::new(kind, Vec2::ZERO);
            planet.name = "Jupiter".to_string();
            universe.sectors.add(RIGHT_SECTOR).with_celestial(planet);
            for index in 0..interacting.len() + waiting.len() {
                universe.ships.add(
                    MOCK_HARVESTING_SHIP_CONFIG_ID,
                    right(100.0, 200.0),
                    0.0,
                    format!("Ship {index}"),
                    ShipBehaviorSaveData::HoldPosition,
                    player,
                );
            }
        },
    );

    let [interacting, waiting] = [interacting, waiting].map(|ships| {
        let ships = ships.iter().map(|x| format!("Ship {x}"));
        let ships = ships.map(|x| find_by_name(&mut app, &x).into());
        ships.collect::<Vec<_>>()
    });
    let mut queue = InteractionQueue::new(2);
    queue.restore(interacting, waiting);
    let planet = find_by_name(&mut app, "Jupiter");
    app.world_mut().entity_mut(planet).insert(queue);
    select(&mut app, "Jupiter");
    app
}

#[test]
fn ships_in_an_interaction_queue_can_be_selected() {
    let mut app = create_app_with_interaction_queue(&[3, 1], &[4, 0, 2]);
    let title = "Interaction Queue (2/2, 3 waiting)";
    assert_eq!(["Jupiter"], *visible_rows(&app));

    // Nobody would know who's next if they were sorted by anything else
    click(&mut app, title);
    let expected = ["Jupiter", "Ship 3", "Ship 1", "Ship 4", "Ship 0", "Ship 2"];
    assert_eq!(expected, *visible_rows(&app));
    let line = find_text(&app, "Waiting for their turn:").center().y;
    assert!(find_row(&app, "Ship 1").bottom() < line);
    assert!(find_row(&app, "Ship 4").top() > line);
    // That's how egui complains in debug builds
    assert!(!is_visible(&app, "First use of"));

    click(&mut app, title);
    assert_eq!(["Jupiter"], *visible_rows(&app));
    click(&mut app, title);

    let position = find_row(&app, "Ship 0").center();
    click_at(&mut app, position);
    assert_eq!(["Ship 0"], *selection(&mut app));
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn nobody_waits_for_as_long_as_there_is_space() {
    let mut app = create_app_with_interaction_queue(&[0], &[]);
    click(&mut app, "Interaction Queue (1/2)");
    assert_eq!(["Jupiter", "Ship 0"], *visible_rows(&app));
    assert!(!is_visible(&app, "Waiting"));

    let planet = find_by_name(&mut app, "Jupiter");
    let queue = InteractionQueue::new(2);
    app.world_mut().entity_mut(planet).insert(queue);
    run_ticks(&mut app, 5);
    assert_eq!(["Jupiter"], *visible_rows(&app));
    find_text(&app, "Interaction Queue (0/2)");
    find_text(&app, "Empty");
}

/// Whoever wants to undock is still docked, so they are part of both lists.
#[test]
fn ships_waiting_for_a_docking_bay_can_be_selected() {
    let mut app = create_app_with_ships(5);
    let ships = [0, 1, 2, 3, 4].map(|x| find_by_name(&mut app, &format!("Ship {x}")).into());
    let mut bay = DockingBay::new(2, 1);
    bay.restore_docked_ship(ships[0]);
    bay.restore_docked_ship(ships[3]);
    bay.restore_queues([ships[4], ships[1], ships[2]], [ships[3], ships[0]], [], []);
    let station = find_by_name(&mut app, "Our Station");
    app.world_mut().entity_mut(station).insert(bay);
    select(&mut app, "Our Station");
    find_text(&app, "2 / 2, 5 waiting");
    click(&mut app, DOCKING_BAY);
    assert_eq!(["Ship 0", "Ship 3"], *visible_rows(&app));

    let title = "Queue (5)";
    assert!(find_text(&app, title).bottom() < find_row(&app, "Ship 0").top());
    find_text(&app, "Docking or undocking right now (0 / 1)");

    click(&mut app, title);
    let docked = ["Ship 0", "Ship 3"];
    let waiting = ["Ship 3", "Ship 0", "Ship 4", "Ship 1", "Ship 2"];
    assert_eq!([&waiting[..], &docked].concat(), visible_rows(&app));
    assert!(find_text(&app, "Undocking (2)").top() < find_text(&app, "Docking (3)").top());
    assert!(!is_visible(&app, "First use of"));

    let position = find_row(&app, "Ship 1").center();
    click_at(&mut app, position);
    assert_eq!(["Ship 1"], *selection(&mut app));

    // Everything that gets selected starts with a collapsed queue
    let ship = find_by_name(&mut app, "Ship 1");
    deselect(&mut app, ship);
    select(&mut app, "Our Station");
    click(&mut app, DOCKING_BAY);
    assert_eq!(docked, *visible_rows(&app));
    click(&mut app, title);
    click(&mut app, title);
    assert_eq!(docked, *visible_rows(&app));
}

#[test]
fn ships_on_their_way_in_or_out_of_a_docking_bay_can_be_selected() {
    let mut app = create_app_with_ships(3);
    let ships = [0, 1, 2].map(|x| find_by_name(&mut app, &format!("Ship {x}")).into());
    let mut bay = DockingBay::new(5, 2);
    bay.restore_docked_ship(ships[1]);
    bay.restore_queues([], [], [ships[2]], [ships[0]]);
    let station = find_by_name(&mut app, "Our Station");
    app.world_mut().entity_mut(station).insert(bay);
    select(&mut app, "Our Station");
    click(&mut app, DOCKING_BAY);
    assert_eq!(["Ship 1"], *visible_rows(&app));

    click(&mut app, "Docking or undocking right now (2 / 2)");
    assert_eq!(["Ship 0", "Ship 2", "Ship 1"], *visible_rows(&app));
    click(&mut app, "Docked (1 / 5)");
    assert_eq!(["Ship 0", "Ship 2"], *visible_rows(&app));

    let position = find_row(&app, "Ship 2").center();
    click_at(&mut app, position);
    assert_eq!(["Ship 2"], *selection(&mut app));
}

#[test]
fn nobody_waits_for_an_empty_docking_bay() {
    let mut app = create_app_with_docked_ships();
    let position = find_text(&app, "Queue (Empty)").center();
    assert!(!is_visible(&app, "aiting"));
    click_at(&mut app, position);
    find_text(&app, "Nobody is waiting");
}
