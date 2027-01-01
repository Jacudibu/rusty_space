//! The window in which players design their ships.

use crate::*;
use common::session_data::ShipConfigurationManifest;
use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
use common::types::ship_role::DefaultShipRole;
use game_data::{
    GAS_COLLECTOR_ID, ORE_BAY_ID, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID, ShipModuleId,
};

fn toggle_window(app: &mut App) {
    press_key(app, KeyCode::KeyT, Key::Character("t".into()));
    run_ticks(app, 5);
}

fn our_faction(app: &App) -> PersistentFactionId {
    app.world().resource::<LocalPlayerFaction>().faction_id
}

const SLOT_1: &str = "Slot 1 (Weapon S)";
const SLOT_2: &str = "Slot 2 (Weapon S)";
const SLOT_3: &str = "Slot 3 (Internal S)";
const SLOT_4: &str = "Slot 4 (Internal S)";

fn design(name: &str, modules: &[Option<ShipModuleId>], role: DefaultShipRole) -> ShipDesign {
    ShipDesign {
        name: name.to_string(),
        hull: SHIP_HULL_MINER_ID,
        modules: modules.to_vec(),
        ammunition: 0,
        role,
    }
}

fn digger(name: &str) -> ShipDesign {
    let role = DefaultShipRole::MineClosestOre;
    design(name, &[None, Some(ORE_MINING_LASER_ID), None, None], role)
}

/// Nothing executes commands in here, but the result would be the same.
fn execute(app: &mut App, faction: PersistentFactionId, change: &ShipTemplateChange) {
    let world = app.world_mut();
    let mut templates = world.resource::<ShipConfigurationManifest>().clone();
    let mut next_ids = world.resource::<NextPersistentIds>().clone();
    let (hulls, modules) = (world.resource(), world.resource());
    change
        .apply(faction, &mut templates, hulls, modules, &mut next_ids)
        .unwrap();
    world.insert_resource(templates);
    world.insert_resource(next_ids);
}

/// The changes the player wanted to make since the last time this was called.
fn take_changes(app: &mut App) -> Vec<ShipTemplateChange> {
    let commands = take_commands(app).into_iter();
    commands
        .map(|x| match x {
            PlayerCommand::ChangeShipTemplate(change) => change,
            x => panic!("Unexpected command: {x:?}"),
        })
        .collect()
}

/// Opens the dropdown behind the given label.
fn open_dropdown(app: &mut App, label: &str) {
    let label = find_text(app, label);
    let visible_text = app.world().resource::<VisibleText>().0.iter();
    let same_row = visible_text.filter(|(_, x)| (x.center().y - label.center().y).abs() < 5.0);
    let mut behind_label = same_row.filter(|(_, x)| x.left() > label.right());
    let position = behind_label.next().unwrap().1.center();
    click_at(app, position);
}

fn pick(app: &mut App, label: &str, option: &str) {
    open_dropdown(app, label);
    let position = find_all(app, option).last().unwrap().center();
    click_at(app, position);
}

fn click_button_of_miner(app: &mut App, button: &str) {
    // Builder, Harvester, Miner, Transport
    let miner = find_all(app, button)[2].center();
    click_at(app, miner);
}

#[test]
fn ships_can_be_designed() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    let expected = [
        // The text field is still empty, that's only what the ship would be called
        ["Name", "Fancy Ship", "", "Hull", "Miner"].as_slice(),
        &[SLOT_1, "Empty", SLOT_2, "Empty"],
        &[SLOT_3, "Empty", SLOT_4, "Empty"],
        &["Ammunition", "0"],
        &["Default Role", "Trade", "Stats", "Inventory Size: 60"],
    ];
    assert_text_below(&app, "New Template", &expected.concat());

    click(&mut app, "Fancy Ship");
    send_event(&mut app, egui::Event::Text("Digger".to_string()));
    pick(&mut app, SLOT_2, "Mining Laser");
    let expected = [
        ["Name", "Digger", "Hull", "Miner"],
        [SLOT_1, "Empty", SLOT_2, "Mining Laser"],
        [SLOT_3, "Empty", SLOT_4, "Empty"],
        ["Ammunition", "0", "Default Role", "Mine Closest Ore"],
    ];
    let expected = [&expected.concat()[..], &["Stats", "Inventory Size: 60"]];
    assert_text_below(&app, "New Template", &expected.concat());
    assert!(is_visible(&app, "Ore Mining Strength: 10"));
    let expected = ["55 x Refined Metals", "74 x Wafers", "Save", "Cancel"];
    assert_text_below(&app, "Required Materials", &expected);
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Save");
    let expected = ShipTemplateChange::Create(digger("Digger"));
    assert_eq!(vec![expected], take_changes(&mut app));
    assert!(is_visible(&app, "Close (T)"));
}

#[test]
fn only_our_own_templates_are_visible() {
    let mut app = create_app();
    let ours = our_faction(&app);
    for (faction, name) in [
        (ours, "Our Digger"),
        (PersistentFactionId::next(), "Their Digger"),
    ] {
        execute(&mut app, faction, &ShipTemplateChange::Create(digger(name)));
    }
    toggle_window(&mut app);
    let builder = ["Builder", "Miner", "2 x Construction Tool", "Construct"];
    let harvester = [
        "Harvester",
        "Miner",
        "2 x Gas Collector, 2 x Gas Tank",
        "Harvest Closest Gas",
    ];
    let miner = [
        "Miner",
        "Miner",
        "2 x Mining Laser, 2 x Ore Bay",
        "Mine Closest Ore",
    ];
    let ours = [
        "Our Digger",
        "Miner",
        "1 x Mining Laser",
        "Mine Closest Ore",
    ];
    let transporter = ["Transport", "Transporter", "2 x Cargo Bay", "Trade"];
    let mut expected = Vec::new();
    for template in [builder, harvester, miner, ours, transporter] {
        expected.extend(template);
        expected.extend(["Edit", "Copy", "Delete"]);
    }
    expected.extend(["New Template", "Close (T)"]);
    assert_text_below(&app, "Default Role", &expected);
}

#[test]
fn templates_can_be_changed_and_deleted() {
    let mut app = create_app();
    set_paused(&mut app, true);
    toggle_window(&mut app);

    // That's one of those everyone starts with, but there's nothing special about them
    click_button_of_miner(&mut app, "Edit");
    let expected = ["Name", "Miner", "Hull", "Miner", SLOT_1, "Mining Laser"];
    assert_text_below(&app, "Change Template", &expected);
    pick(&mut app, SLOT_1, "Gas Collector");
    click(&mut app, "Save");
    let modules = [
        GAS_COLLECTOR_ID,
        ORE_MINING_LASER_ID,
        ORE_BAY_ID,
        ORE_BAY_ID,
    ]
    .map(Some);
    let expected = ShipTemplateChange::Update {
        template: MINER,
        design: design("Miner", &modules, DefaultShipRole::MineClosestOre),
    };
    assert_eq!(vec![expected], take_changes(&mut app));
    let new_equipment = "1 x Gas Collector, 1 x Mining Laser, 2 x Ore Bay";
    assert!(is_visible(&app, new_equipment));

    click_button_of_miner(&mut app, "Delete");
    assert!(take_changes(&mut app).is_empty());
    click(&mut app, "Delete this template");
    let expected = ShipTemplateChange::Delete(MINER);
    assert_eq!(vec![expected], take_changes(&mut app));
    assert!(!is_visible(&app, new_equipment));
}

/// Nothing can be ordered anymore, but it's still possible to come up with something new.
#[test]
fn every_template_can_be_deleted() {
    let mut app = create_app_with_shipyards(&[]);
    select(&mut app, "Our Station");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "Order Ships"));

    click(&mut app, "Design Ships (T)");
    for _ in 0..4 {
        click(&mut app, "Delete");
        click(&mut app, "Delete this template");
    }
    assert_eq!(4, take_changes(&mut app).len());
    assert!(!is_visible(&app, "Order Ships"));
    assert_text_below(&app, "Default Role", &["New Template", "Close (T)"]);
}

#[test]
fn every_template_can_be_copied() {
    let mut app = create_app();
    toggle_window(&mut app);
    click_button_of_miner(&mut app, "Copy");
    click(&mut app, "Save");
    let role = DefaultShipRole::MineClosestOre;
    let modules = [
        ORE_MINING_LASER_ID,
        ORE_MINING_LASER_ID,
        ORE_BAY_ID,
        ORE_BAY_ID,
    ]
    .map(Some);
    let copy = design("Miner (Copy)", &modules, role);
    let expected = ShipTemplateChange::Create(copy);
    assert_eq!(vec![expected], take_changes(&mut app));
}

#[test]
fn default_roles_fit_the_equipment() {
    let mut app = create_app();
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let ores = vec![IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID];
    app.world_mut()
        .entity_mut(sector)
        .insert(SectorWithAsteroids::new(Vec2::X, ores));
    toggle_window(&mut app);
    click(&mut app, "New Template");
    pick(&mut app, SLOT_1, "Mining Laser");

    open_dropdown(&mut app, "Default Role");
    let options = [
        "Hold Position",
        "Mine Closest Ore",
        "Mine Crystal Ore",
        "Mine Iron Ore",
        "Trade",
    ];
    let text = visible_text(&app);
    assert!(text.ends_with(&options), "{text:?}");
    click(&mut app, "Mine Crystal Ore");
    assert_text_below(&app, "Default Role", &["Mine Crystal Ore"]);

    // This one isn't able to mine, but nobody has to start all over again just to have a look at it
    pick(&mut app, "Hull", "Transporter");
    assert!(!is_visible(&app, SLOT_1));
    assert_text_below(&app, "Slot 1 (Internal S)", &["Empty"]);
    assert_text_below(&app, "Default Role", &["Trade"]);
    pick(&mut app, "Hull", "Miner");
    assert_text_below(&app, SLOT_1, &["Mining Laser"]);
    assert_text_below(&app, "Default Role", &["Mine Crystal Ore"]);

    pick(&mut app, SLOT_1, "Construction Tool");
    assert_text_below(&app, "Default Role", &["Construct"]);
}

/// Commands are only executed once the game continues. Until then, it should look like that has already happened.
#[test]
fn new_templates_can_be_ordered_during_a_break() {
    let mut app = create_app_with_shipyards(&[]);
    select(&mut app, "Our Station");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);

    click(&mut app, "Design Ships (T)");
    click(&mut app, "New Template");
    click(&mut app, "Save");
    click(&mut app, "Close (T)");
    assert!(!is_visible(&app, "New Template"));

    click(&mut app, "Builder");
    click(&mut app, "Fancy Ship");
    click(&mut app, "Order");
    assert_text_below(&app, "Queue", &["⬆", "x", "1 x Fancy Ship"]);

    let commands = take_commands(&mut app);
    let [create, order] = commands.as_slice() else {
        panic!("Unexpected commands: {commands:?}");
    };
    let PlayerCommand::ChangeShipTemplate(create) = create else {
        panic!("Unexpected command: {create:?}");
    };
    let PlayerCommand::ChangeShipOrders { change, .. } = order else {
        panic!("Unexpected command: {order:?}");
    };
    let ShipOrderChange::Add { template, .. } = change else {
        panic!("Unexpected change: {change:?}");
    };
    let faction = our_faction(&app);
    execute(&mut app, faction, create);
    let templates = app.world().resource::<ShipConfigurationManifest>();
    let ordered = &templates.get_latest(template).unwrap().design;
    assert_eq!("Fancy Ship", ordered.name);
}

#[test]
fn drafts_are_still_there_after_closing_the_window() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    // That's also the shortcut to close the window
    click(&mut app, "Fancy Ship");
    press_key(&mut app, KeyCode::KeyT, Key::Character("t".into()));
    assert_text_below(&app, "Name", &["t"]);

    // Clicking on something else ends the input
    click(&mut app, "New Template");
    toggle_window(&mut app);
    assert!(!is_visible(&app, "New Template"));
    toggle_window(&mut app);
    assert_text_below(&app, "Name", &["t"]);

    click(&mut app, "Cancel");
    assert!(is_visible(&app, "Close (T)"));
    assert!(take_commands(&mut app).is_empty());
}

/// The template that's being changed might not exist in there.
#[test]
fn drafts_do_not_end_up_in_another_universe() {
    let mut app = create_app();
    let data = create_snapshot(app.world_mut());
    toggle_window(&mut app);
    click(&mut app, "New Template");

    load_universe(app.world_mut(), data);
    app.update();
    while app.world().contains_resource::<State<LoadingState>>() {
        app.update();
    }
    run_ticks(&mut app, 5);
    assert!(!is_visible(&app, "New Template"));
    toggle_window(&mut app);
    assert!(is_visible(&app, "Close (T)"));
}
