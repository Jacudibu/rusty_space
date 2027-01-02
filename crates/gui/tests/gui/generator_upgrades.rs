//! What's been added to a generator, and the window with everything that could be added.

use super::*;
use common::commands::GeneratorUpgradeChange;
use common::components::{GeneratorUpgrades, UpgradeState};
use game_data::GeneratorUpgradeId;

const OPEN: &str = "+ Add Upgrade";
const ADD: &str = "Add Upgrade";

/// Nobody executes any commands in here, so all of them are pending forever.
fn create_app_with_outbox() -> App {
    let mut app = create_app();
    app.init_resource::<CommandOutbox>();
    app
}

fn take_commands(app: &mut App) -> Vec<PlayerCommand> {
    std::mem::take(&mut app.world_mut().resource_mut::<CommandOutbox>().0)
}

fn id(name: &str) -> GeneratorUpgradeId {
    GeneratorUpgradeId::from_name(name)
}

fn change(change: GeneratorUpgradeChange) -> PlayerCommand {
    let sector = LEFT_SECTOR;
    PlayerCommand::ChangeGeneratorUpgrades { sector, change }
}

fn add(name: &str, ore: Option<ItemId>) -> PlayerCommand {
    let upgrade = id(name);
    change(GeneratorUpgradeChange::Add { upgrade, ore })
}

fn remove(name: &str) -> PlayerCommand {
    let upgrade = id(name);
    change(GeneratorUpgradeChange::Remove { upgrade })
}

/// The generator is already selected.
fn install(app: &mut App, upgrades: &[(&str, Option<ItemId>)], state: UpgradeState) -> Entity {
    let generator = select(app, GENERATOR);
    let mut installed = GeneratorUpgrades::default();
    for (name, ore) in upgrades {
        installed.add(id(name), *ore);
    }
    for upgrade in &mut installed.installed {
        upgrade.state = state;
    }
    let world = app.world_mut();
    world.get_mut::<Generator>(generator).unwrap().upgrades = installed;
    run_ticks(app, 5);
    generator
}

fn add_asteroids(app: &mut App) {
    let sector = find_sector(app, LEFT_SECTOR);
    let ores = vec![IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID];
    let asteroids = SectorWithAsteroids::new(Vec2::X, ores);
    app.world_mut().entity_mut(sector).insert(asteroids);
    run_ticks(app, 2);
}

/// The last one is the button, which has the same text as the title of the window.
fn click_add(app: &mut App) {
    let button = find_all(app, ADD).pop().unwrap();
    click_at(app, button.center());
}

#[test]
fn upgrades_are_added_from_a_list() {
    let mut app = create_app_with_outbox();
    select(&mut app, GENERATOR);
    find_text(&app, "0 / 3");
    click(&mut app, OPEN);
    for title in ["Everywhere", "Asteroids", "Star and Planets"] {
        find_text(&app, title);
    }
    click(&mut app, "Slipstream");
    find_text(&app, "Up to three times: +25 %, +40 %, +50 %");
    // There are two stations with four modules each
    find_text(&app, "4 + 0.2 per station module");
    find_text(&app, "6");
    click_add(&mut app);
    assert_eq!(vec![add("slipstream", None)], take_commands(&mut app));

    // It looks as if it has already happened
    assert!(find_all(&app, ADD).is_empty());
    find_text(&app, "1 / 3");
    find_text(&app, "+25 % speed");
    find_text(&app, "Waiting for goods");
    for expected in ["2 / 3", "3 / 3"] {
        click(&mut app, "+");
        assert_eq!(vec![add("slipstream", None)], take_commands(&mut app));
        find_text(&app, expected);
    }
    find_text(&app, "+50 % speed");
    assert!(!is_visible(&app, OPEN));
    click(&mut app, "+");
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "-");
    assert_eq!(vec![remove("slipstream")], take_commands(&mut app));
    find_text(&app, "2 / 3");
}

#[test]
fn impossible_upgrades_tell_why() {
    let mut app = create_app_with_outbox();
    install(
        &mut app,
        &[("deep_storage", None), ("overdrive", None)],
        UpgradeState::Running,
    );
    click(&mut app, OPEN);
    find_text(&app, "Already added");
    find_text(&app, "Already 1 x");
    for (name, reason, amount) in [
        ("Rich Veins", "No asteroid field", 3),
        ("Orbital Lock", "No star", 2),
    ] {
        assert_eq!(amount, find_all(&app, reason).len());
        click(&mut app, name);
        // It's also right above the button
        assert_eq!(amount + 1, find_all(&app, reason).len());
        click_add(&mut app);
        assert!(take_commands(&mut app).is_empty());
    }

    press_escape(&mut app);
    assert!(!is_visible(&app, "No star"));
    assert!(!is_visible(&app, "Save (F5)"));
}

#[test]
fn players_choose_an_ore() {
    let mut app = create_app_with_outbox();
    add_asteroids(&mut app);
    select(&mut app, GENERATOR);
    click(&mut app, OPEN);
    click(&mut app, "Transmutation");
    click(&mut app, "Iron Ore");
    click(&mut app, "Copper Ore");
    click_add(&mut app);
    let expected = add("transmutation", Some(COPPER_ORE_ITEM_ID));
    assert_eq!(vec![expected.clone()], take_commands(&mut app));
    find_text(&app, "25 % of others become Copper Ore");

    // There can only be a single one
    click(&mut app, OPEN);
    click(&mut app, "Already 1 x");
    click(&mut app, "Copper Ore");
    assert!(!is_visible(&app, "Iron Ore"));
    click_add(&mut app);
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn goods_tell_how_long_they_last() {
    const EMITTERS: ItemId = ItemId::from_name("shield_emitter_item");
    let mut app = create_app_with_outbox();
    let upgrades = [("shield_harmonics", None); 2];
    let generator = install(&mut app, &upgrades, UpgradeState::Running);
    find_text(&app, "Running");
    find_text(&app, "empty");
    // 2.6 for each of them
    find_text(&app, "6 / min");
    for (amount, expected) in [(5, "< 1 min"), (13, "3 min")] {
        give(&mut app, generator, EMITTERS, amount);
        run_ticks(&mut app, 2);
        find_text(&app, expected);
    }
}

#[test]
fn nobody_forgets_about_the_asteroids() {
    let mut app = create_app_with_outbox();
    add_asteroids(&mut app);
    install(
        &mut app,
        &[("asteroid_deflector", None)],
        UpgradeState::Running,
    );
    assert!(!is_visible(&app, "would destroy any station"));
    click(&mut app, "x");
    find_text(
        &app,
        "Asteroids are going to destroy all 2 stations in this sector.",
    );
    click(&mut app, "Keep It");
    assert!(take_commands(&mut app).is_empty());
    assert!(!is_visible(&app, "Keep It"));

    click(&mut app, "x");
    click(&mut app, "Remove Anyway");
    let expected = vec![remove("asteroid_deflector")];
    assert_eq!(expected, take_commands(&mut app));
    find_text(&app, "0 / 3");

    // It ran out of goods instead
    let mut app = create_app_with_outbox();
    add_asteroids(&mut app);
    install(
        &mut app,
        &[("asteroid_deflector", None)],
        UpgradeState::Stopped,
    );
    find_text(&app, "Stopped");
    assert!(is_visible(&app, "Asteroids are coming back"));
}

#[test]
fn upgrades_of_others_can_not_be_changed() {
    let mut app = create_app_with_outbox();
    let upgrades = [("slipstream", None), ("slipstream", None)];
    let generator = install(&mut app, &upgrades, UpgradeState::Running);
    let their_station = find_by_name(&mut app, "Their Station");
    let faction_id = get::<Owner>(&app, their_station).faction_id;
    app.world_mut()
        .entity_mut(generator)
        .insert(Owner { faction_id });
    run_ticks(&mut app, 5);
    find_text(&app, "2 x");
    for text in ["+", "-", OPEN] {
        assert!(find_all(&app, text).is_empty());
    }
}
