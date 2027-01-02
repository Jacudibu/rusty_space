//! What's left of the map once the camera is far away.

use crate::fleets::{add_fleet, join};
use crate::*;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use common::types::map_layout::MapLayout;
use common::types::sector_size::SectorSize;

const SECTOR: &str = "[0,0]";

fn zoom_out(app: &mut App, steps: f32) {
    let window = single::<Window>(app);
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: -steps,
        window,
        phase: TouchPhase::Moved,
    });
    // That's animated
    run_ticks(app, 30);
}

#[test]
fn sectors_have_a_summary_when_zoomed_out() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, SECTOR));

    zoom_out(&mut app, 10.0);
    assert!(is_visible(&app, SECTOR));
    // Both stations
    find_text(&app, "2");
    let energy = |app: &App| {
        let text = visible_text(app).into_iter().find(|x| x.ends_with(" %"));
        text.map(|x| x.trim_end_matches(" %").parse::<u32>().unwrap())
    };
    let before = energy(&app).unwrap();
    assert!((1..100).contains(&before), "{before}");

    let generator = find_by_name(&mut app, GENERATOR);
    give(&mut app, generator, ENERGY_CELL_ITEM_ID, 10);
    app.update();
    assert!(energy(&app).unwrap() > before);

    // Nobody owns it anymore
    let sector = find_sector(&mut app, LEFT_SECTOR);
    app.world_mut().entity_mut(sector).remove::<Owner>();
    app.update();
    assert_eq!(None, energy(&app));

    zoom_out(&mut app, -10.0);
    assert!(!is_visible(&app, SECTOR));
}

#[test]
fn fleets_are_where_most_of_their_ships_are() {
    let mut app = create_app();
    let ship = find_by_name(&mut app, "Our Ship");
    let first = add_fleet(&mut app, "Vanguard");
    let without_ships = add_fleet(&mut app, "Nobody");
    join(&mut app, ship, first);
    zoom_out(&mut app, 10.0);
    assert!(is_visible(&app, "Vanguard"));
    assert!(!is_visible(&app, "Nobody"));

    let other_ship = find_by_name(&mut app, "Their Ship");
    join(&mut app, other_ship, without_ships);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "2 fleets"));
    assert!(!is_visible(&app, "Vanguard"));
}

#[test]
fn clusters_share_a_single_name_from_far_away() {
    let mut app = create_app();
    let mut map = SystemState::<CurrentMap>::new(app.world_mut());
    let map = map.get(app.world()).unwrap();
    let map = map.generator();
    let cluster = map.name_of_cluster_with(map.home()).unwrap();
    let sectors = map.sectors_within(1e4);
    let sectors = sectors.filter(|x| map.name_of_cluster_with(*x).as_ref() == Some(&cluster));
    let layout = app.world().resource::<MapLayout>();
    let sectors: Vec<_> = sectors
        .filter(|x| *x != LEFT_SECTOR)
        .map(|x| {
            let sector = Sector::new(x, map.position_of(x), SectorSize::NORMAL, layout);
            (sector, Name::new(map.name_of(x)))
        })
        .collect();
    let names: Vec<_> = sectors.iter().map(|(_, name)| name.to_string()).collect();
    assert!(names.len() > 1);
    app.world_mut().spawn_batch(sectors);

    zoom_out(&mut app, 10.0);
    assert!(names.iter().all(|x| is_visible(&app, x)));
    assert!(!visible_text(&app).contains(&cluster.as_str()));

    zoom_out(&mut app, 6.0);
    assert!(!names.iter().any(|x| is_visible(&app, x)));
    let positions = find_all(&app, &cluster);
    assert!(!positions.is_empty());
    // Includes the outline around the text
    let center = positions[0].center();
    assert!(positions.iter().all(|x| x.center().distance(center) < 3.0));
}

#[test]
fn names_do_not_cover_warnings() {
    let mut app = create_app();
    let generator = find_by_name(&mut app, GENERATOR);
    give(&mut app, generator, ENERGY_CELL_ITEM_ID, 1000);
    // The warning would be right between both of them
    let neighbor = [Hex::new(0, 1), Hex::new(0, -1)].map(|x| {
        let layout = app.world().resource::<MapLayout>();
        Sector::new(x, x.into(), SectorSize::NORMAL, layout)
    });
    let above = neighbor
        .into_iter()
        .max_by(|a, b| a.world_pos.y.total_cmp(&b.world_pos.y));
    app.world_mut()
        .spawn((above.unwrap(), Name::new("Neighbor")));

    zoom_out(&mut app, 17.0);
    assert!(is_visible(&app, SECTOR));
    assert!(is_visible(&app, "Neighbor"));

    app.world_mut()
        .resource_scope(|world, items: Mut<ItemManifest>| {
            let mut inventory = world.get_mut::<Inventory>(generator).unwrap();
            let cells = inventory.get(&ENERGY_CELL_ITEM_ID).unwrap().current;
            inventory.remove_item(ENERGY_CELL_ITEM_ID, cells, &items);
        });
    app.update();
    assert!(is_visible(&app, SECTOR));
    assert!(!is_visible(&app, "Neighbor"));
}

#[test]
fn tab_opens_the_overview_instead_of_selecting_a_button() {
    let mut app = create_app();
    run_ticks(&mut app, 5);
    press_key(&mut app, KeyCode::Tab, Key::Tab);
    run_ticks(&mut app, 30);
    assert!(is_visible(&app, SECTOR));

    // Shortcuts would be ignored if there was a selected button
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    assert!(is_visible(&app, "Click on the map to place it"));
    press_key(&mut app, KeyCode::Tab, Key::Tab);
    run_ticks(&mut app, 30);
    assert!(!is_visible(&app, SECTOR));
}
