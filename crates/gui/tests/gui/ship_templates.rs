//! The window in which players design their ships.

use crate::*;
use common::session_data::ShipConfigurationManifest;
use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
use common::types::ship_role::DefaultShipRole;
use game_data::{AMMUNITION_ITEM_ID, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID, ShipModuleId};

fn toggle_window(app: &mut App) {
    press_key(app, KeyCode::KeyT, Key::Character("t".into()));
    run_ticks(app, 5);
}

fn our_faction(app: &App) -> PersistentFactionId {
    app.world().resource::<LocalPlayerFaction>().faction_id
}

fn design(name: &str, modules: &[Option<ShipModuleId>], role: DefaultShipRole) -> ShipDesign {
    ShipDesign {
        name: name.to_string(),
        hull: SHIP_HULL_MINER_ID,
        modules: modules.to_vec(),
        ammunition: 0,
        icon: ShipIcon::default(),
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

/// Slots without a module show their size instead.
fn click_on_empty_slot(app: &mut App, index: usize) {
    let slot = find_all(app, "S")[index].center();
    click_at(app, slot);
}

fn our_design(app: &App, template: ShipTemplateId) -> ShipDesign {
    let templates = app.world().resource::<ShipConfigurationManifest>();
    templates.get_latest(&template).unwrap().design.clone()
}

/// The number behind the name of a stat.
fn stat(app: &App, name: &str) -> String {
    let text = visible_text(app);
    let index = text.iter().position(|x| *x == name).unwrap();
    text[index + 1].to_string()
}

#[test]
fn ships_can_be_designed() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    // The name is still empty, that's only what the ship would be called
    assert_text_below(&app, "Name", &["Fancy Ship", "", "Hull"]);
    assert!(is_visible(&app, "Fancy Ship *"));
    assert_eq!("-", stat(&app, "Mining"));

    click(&mut app, "Fancy Ship");
    send_event(&mut app, egui::Event::Text("Digger".to_string()));
    click_on_empty_slot(&mut app, 1);
    assert!(is_visible(&app, "Weapon Slot (S)"));
    click(&mut app, "Mining Laser");
    assert_text_below(&app, "Name", &["Digger", "Hull"]);
    assert_eq!("10/s", stat(&app, "Mining"));
    assert_text_below(&app, "Default Role", &["Mine Closest Ore"]);
    assert_text_below(&app, "Materials", &["Refined Metals", "55", "Wafers", "74"]);
    assert!(is_visible(&app, "Without an ore bay"));
    assert!(take_commands(&mut app).is_empty());

    set_paused(&mut app, true);
    click(&mut app, "Apply");
    let expected = ShipTemplateChange::Create(digger("Digger"));
    assert_eq!(vec![expected], take_changes(&mut app));
    // It's one of the others now, and still selected
    assert!(!is_visible(&app, "Digger *"));
    assert_text_below(&app, "Name", &["Digger", "Hull"]);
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
    // The numbers are how many of them there are
    let text = visible_text(&app);
    let end = text.iter().position(|x| *x == "New Template").unwrap();
    let templates = text[..end].iter().filter(|x| x.parse::<u32>().is_err());
    let expected = ["Builder", "Harvester", "Miner", "Our Digger", "Transport"];
    let templates: Vec<_> = templates.copied().collect();
    assert!(templates.ends_with(&expected), "{templates:?}");
}

#[test]
fn templates_can_be_changed_and_deleted() {
    let mut app = create_app();
    set_paused(&mut app, true);
    toggle_window(&mut app);

    // That's one of those everyone starts with, but there's nothing special about them
    click(&mut app, "Harvester");
    assert_eq!("20/s", stat(&app, "Gas Harvesting"));
    // The first slot is always the one that's selected
    click(&mut app, "Mining Laser");
    assert!(is_visible(&app, "Harvester *"));
    assert!(take_changes(&mut app).is_empty());

    // There's no need to apply it before looking at another one
    click(&mut app, "Builder");
    assert_eq!("-", stat(&app, "Gas Harvesting"));
    click(&mut app, "Harvester *");
    assert_eq!("10/s", stat(&app, "Gas Harvesting"));
    assert_eq!("10/s", stat(&app, "Mining"));
    click(&mut app, "Apply");
    let mut expected = our_design(&app, HARVESTER);
    expected.modules[0] = Some(ORE_MINING_LASER_ID);
    let expected = ShipTemplateChange::Update {
        template: HARVESTER,
        design: expected,
    };
    assert_eq!(vec![expected], take_changes(&mut app));
    assert!(!is_visible(&app, " *"));
    assert_eq!("10/s", stat(&app, "Mining"));

    click(&mut app, "Delete");
    assert!(take_changes(&mut app).is_empty());
    click(&mut app, "Delete this template");
    let expected = ShipTemplateChange::Delete(HARVESTER);
    assert_eq!(vec![expected], take_changes(&mut app));
    assert!(!is_visible(&app, "Harvester"));
}

#[test]
fn changes_can_be_discarded() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "Beam");
    assert!(is_visible(&app, "Builder *"));
    assert_eq!("20/s", stat(&app, "Beam Damage"));
    click(&mut app, "Discard");
    assert!(!is_visible(&app, " *"));
    assert_eq!("-", stat(&app, "Beam Damage"));

    // Nothing has changed, so there's nothing to apply either
    click(&mut app, "Apply");
    click(&mut app, "New Template");
    click(&mut app, "Discard");
    assert!(!is_visible(&app, " *"));
    assert_text_below(&app, "Name", &["Builder", "Hull"]);
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn stats_show_what_a_module_would_change() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    click_on_empty_slot(&mut app, 2);
    assert!(is_visible(&app, "Internal Slot (S)"));

    let armor = find_text(&app, "Armor Plating").center();
    move_mouse(&mut app, armor);
    run_ticks(&mut app, 2);
    assert_text_below(&app, "Hull Points", &["650", "+250"]);
    assert_text_below(&app, "Weight", &["56", "+16"]);
    move_mouse(&mut app, egui::Pos2::ZERO);
    run_ticks(&mut app, 2);
    assert_text_below(&app, "Hull Points", &["400", "Flying"]);
}

#[test]
fn the_same_module_can_be_used_in_all_slots() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    click(&mut app, "Change all 2 of them");
    click(&mut app, "Beam");
    assert_eq!("40/s", stat(&app, "Beam Damage"));

    // Ctrl does the same, and only affects the same kind of slots
    click(&mut app, "Change all 2 of them");
    let ctrl = KeyCode::ControlLeft;
    change_key(&mut app, ctrl, Key::Control, ButtonState::Pressed);
    click(&mut app, "Kinetic Gun");
    change_key(&mut app, ctrl, Key::Control, ButtonState::Released);
    assert_eq!("-", stat(&app, "Beam Damage"));
    assert_eq!("40/s", stat(&app, "Kinetic Damage"));
    assert_eq!(2, find_all(&app, "S").len());

    // Only a single one without any of them
    click(&mut app, "Empty");
    assert_eq!("20/s", stat(&app, "Kinetic Damage"));
}

#[test]
fn right_clicks_empty_a_slot() {
    let mut app = create_app();
    toggle_window(&mut app);
    click(&mut app, "New Template");
    let slot = find_all(&app, "S")[1].center();
    click_at(&mut app, slot);
    click(&mut app, "Beam");
    assert_eq!("20/s", stat(&app, "Beam Damage"));

    move_mouse(&mut app, slot);
    for pressed in [true, false] {
        change_mouse_button(&mut app, slot, egui::PointerButton::Secondary, pressed);
    }
    run_ticks(&mut app, 2);
    assert_eq!("-", stat(&app, "Beam Damage"));
    assert_eq!(4, find_all(&app, "S").len());
}

#[test]
fn players_decide_how_much_ammunition_is_on_board() {
    let mut app = create_app();
    set_paused(&mut app, true);
    toggle_window(&mut app);
    click(&mut app, "New Template");
    assert!(is_visible(&app, "Not needed"));
    click(&mut app, "Kinetic Gun");
    assert!(is_visible(&app, "This ship needs ammunition"));

    // The number behind the slider can be typed in as well. There's a limit for it.
    click(&mut app, "0");
    send_event(&mut app, egui::Event::Text("99999".to_string()));
    app.update();
    click(&mut app, "Ship Templates");
    assert!(!is_visible(&app, "This ship needs ammunition"));
    assert!(is_visible(&app, "Lasts for"));
    click(&mut app, "Apply");
    let [ShipTemplateChange::Create(design)] = &take_changes(&mut app)[..] else {
        panic!("There should be a new template");
    };
    let items = app.world().resource::<ItemManifest>();
    let space = 60 / items[AMMUNITION_ITEM_ID].size;
    assert_eq!(space, design.ammunition);
}

#[test]
fn icons_of_ships_can_be_changed() {
    let mut app = create_app();
    set_paused(&mut app, true);
    toggle_window(&mut app);
    click(&mut app, "Change Icon");
    assert!(is_visible(&app, "Ship Icon"));
    assert!(is_visible(&app, "Icons (0 of 6)"));
    let first_sign = find_text(&app, "Signs").left_bottom() + egui::vec2(12.0, 16.0);
    click_at(&mut app, first_sign);
    assert!(is_visible(&app, "Icons (1 of 6)"));
    let first_module = find_text(&app, "Ship Modules").left_bottom() + egui::vec2(12.0, 16.0);
    click_at(&mut app, first_module);
    assert!(is_visible(&app, "Icons (2 of 6)"));

    // The key for the menu closes one thing at a time
    press_escape(&mut app);
    assert!(!is_visible(&app, "Ship Icon"));
    assert!(!is_visible(&app, "Continue (Esc)"));
    assert!(is_visible(&app, "Builder *"));

    click(&mut app, "Apply");
    let mut design = our_design(&app, BUILDER);
    design.modules.resize(4, None);
    let design = ShipDesign {
        icon: ShipIcon {
            sub_icons: vec![
                SubIcon {
                    image: IconImage::Sign(IconSign::One),
                    position: Vec2::ZERO,
                    size: SubIcon::DEFAULT_SIZE,
                },
                SubIcon {
                    image: IconImage::ShipModule(ShipModuleId::from_name("armor_plating")),
                    position: Vec2::new(0.0, -8.0),
                    size: SubIcon::DEFAULT_SIZE,
                },
            ],
        },
        ..design
    };
    let template = BUILDER;
    let expected = ShipTemplateChange::Update { template, design };
    assert_eq!(vec![expected], take_changes(&mut app));
}

/// Nothing can be ordered anymore, but it's still possible to come up with something new.
#[test]
fn every_template_can_be_deleted() {
    let mut app = create_app_with_shipyards(&[]);
    select(&mut app, "Our Station");
    set_paused(&mut app, true);
    run_ticks(&mut app, 5);
    click(&mut app, "Ship Construction");
    assert!(visible_text(&app).contains(&"Order"));

    click(&mut app, "Design Ships (T)");
    for _ in 0..4 {
        click(&mut app, "Delete");
        click(&mut app, "Delete this template");
    }
    assert_eq!(4, take_changes(&mut app).len());
    assert!(!visible_text(&app).contains(&"Order"));
    assert!(is_visible(&app, "There aren't any templates."));
    click(&mut app, "New Template");
    assert!(is_visible(&app, "Fancy Ship *"));
}

#[test]
fn every_template_can_be_copied() {
    let mut app = create_app();
    set_paused(&mut app, true);
    toggle_window(&mut app);
    click(&mut app, "Harvester");
    click(&mut app, "Copy");
    click(&mut app, "Apply");
    let copy = ShipDesign {
        name: "Harvester (Copy)".to_string(),
        ..our_design(&app, HARVESTER)
    };
    let expected = ShipTemplateChange::Create(copy);
    assert_eq!(vec![expected], take_changes(&mut app));
}

/// In co-op, there might be somebody else who's working on the same template.
#[test]
fn changes_survive_those_of_somebody_else() {
    let mut app = create_app();
    toggle_window(&mut app);
    let faction = our_faction(&app);
    let rename = |app: &mut App, name: &str| {
        let design = ShipDesign {
            name: name.to_string(),
            ..our_design(app, BUILDER)
        };
        let template = BUILDER;
        execute(
            app,
            faction,
            &ShipTemplateChange::Update { template, design },
        );
        run_ticks(app, 2);
    };
    rename(&mut app, "Another Builder");
    assert_text_below(&app, "Name", &["Another Builder", "Hull"]);
    assert!(!is_visible(&app, " *"));

    click(&mut app, "Beam");
    rename(&mut app, "Yet Another Builder");
    assert!(is_visible(&app, "Another Builder *"));
    assert_eq!("20/s", stat(&app, "Beam Damage"));

    let deleted = ShipTemplateChange::Delete(BUILDER);
    execute(&mut app, faction, &deleted);
    run_ticks(&mut app, 2);
    assert!(!is_visible(&app, " *"));
    assert_text_below(&app, "Name", &["Harvester", "Hull"]);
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
    click(&mut app, "Mining Laser");

    click(&mut app, "Mine Closest Ore");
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
    click(&mut app, "Transporter");
    assert!(is_visible(&app, "Internal Slot (S)"));
    assert_text_below(&app, "Default Role", &["Trade"]);
    let hull = find_all(&app, "Miner").pop().unwrap();
    click_at(&mut app, hull.center());
    assert_eq!("10/s", stat(&app, "Mining"));
    assert_text_below(&app, "Default Role", &["Mine Crystal Ore"]);

    click(&mut app, "Construction Tool");
    assert_text_below(&app, "Default Role", &["Construct"]);
}

/// Commands are only executed once the game continues. Until then, it should look like that has already happened.
#[test]
fn new_templates_can_be_ordered_during_a_break() {
    let mut app = create_app_with_shipyards(&[]);
    select(&mut app, "Our Station");
    set_paused(&mut app, true);
    click(&mut app, "Ship Construction");
    click(&mut app, "Design Ships (T)");
    click(&mut app, "New Template");
    click(&mut app, "Apply");
    let close = find_all(&app, CLOSE)[0].center();
    click_at(&mut app, close);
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
    assert_text_below(&app, "Name", &["t", "Hull"]);

    // Clicking on something else ends the input
    click(&mut app, "Ship Templates");
    toggle_window(&mut app);
    assert!(!is_visible(&app, "New Template"));
    toggle_window(&mut app);
    assert_text_below(&app, "Name", &["t", "Hull"]);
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
    assert!(is_visible(&app, "New Template"));
    assert!(!is_visible(&app, " *"));
}
