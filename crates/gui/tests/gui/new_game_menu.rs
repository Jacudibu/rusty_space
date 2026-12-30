use crate::{
    CopiedText, VisibleBubbles, click, click_at, create_app, find_all, find_text, is_visible,
    move_mouse, press_escape, press_mouse_button, send_event, take_sent, visible_text,
};
use bevy::prelude::{App, NextState};
use bevy_egui::{EguiInput, egui};
use common::states::ApplicationState;
use common::types::map_settings::MapSettings;
use game_data::{AsteroidManifest, IRON_ORE_ITEM_ID};
use new_game::{
    MAX_STATIONS_PER_KIND, MapPreset, NewGameSettings, StartNewGameCommand, StartingBase,
    StartingShip, StartingStation, export_settings,
};
use rstest::rstest;
use std::ops::RangeInclusive;
use test_utils::helpers::{leave_universe, run_ticks};

/// All sectors of the map are inside of this.
const PREVIEW_TEXT: &str = "You start in the green sector.";

fn open_menu() -> App {
    let mut app = create_app();
    set_window_size(
        &mut app,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1280.0, 720.0)),
    );
    leave_universe(&mut app);
    click(&mut app, "New Game");
    // The window moves to the center once it knows how large it is
    run_ticks(&mut app, 2);
    app
}

/// It'd be huge without that, because nobody is actually rendering anything.
fn set_window_size(app: &mut App, window: egui::Rect) {
    let world = app.world_mut();
    let mut input = world.query::<&mut EguiInput>().single_mut(world).unwrap();
    input.screen_rect = Some(window);
    run_ticks(app, 5);
}

fn start(app: &mut App) -> NewGameSettings {
    click(app, "Start");
    let mut commands = take_sent::<StartNewGameCommand>(app);
    assert_eq!(1, commands.len());
    commands.remove(0).0
}

fn preset(app: &App, preset: MapPreset) -> MapSettings {
    preset.settings(app.world().resource::<AsteroidManifest>())
}

#[test]
fn nobody_has_to_change_anything() {
    let mut app = open_menu();
    let settings = start(&mut app);
    assert_eq!(preset(&app, MapPreset::Standard), settings.map);
    assert_eq!(StartingBase::default(), settings.base);
    assert!(is_visible(&app, &settings.seed.to_string()));
}

/// Players who come back from their last game want to have another map, but everything else might be the same.
#[test]
fn everything_but_the_seed_is_remembered() {
    let mut app = open_menu();
    click(&mut app, "Rich");
    let before = start(&mut app);
    press_escape(&mut app);
    click(&mut app, "New Game");
    assert_eq!(before, start(&mut app));

    // It doesn't matter that there's nothing in this universe
    let mut next_state = app.world_mut().resource_mut::<NextState<_>>();
    next_state.set(ApplicationState::InGame);
    run_ticks(&mut app, 5);
    leave_universe(&mut app);
    click(&mut app, "New Game");
    let after = start(&mut app);
    assert_ne!(before.seed, after.seed);
    assert_eq!(before.map, after.map);
}

#[test]
fn presets_replace_all_settings_of_the_map() {
    let mut app = open_menu();
    click_slider(&mut app, "Gate cost", 0, 1.0);
    for expected in [MapPreset::Rich, MapPreset::Sparse, MapPreset::Standard] {
        click(&mut app, expected.name());
        assert_eq!(preset(&app, expected), start(&mut app).map);
    }
}

#[test]
fn seeds_are_numbers() {
    let mut app = open_menu();
    let first = start(&mut app).seed;
    click(&mut app, "Random");
    let second = start(&mut app).seed;
    assert_ne!(first, second);

    type_seed(&mut app, "12 apples and 34 pears");
    assert_eq!(1234, start(&mut app).seed);

    click(&mut app, "1234");
    press_key_with(&mut app, egui::Key::A, egui::Modifiers::COMMAND);
    press_key_with(&mut app, egui::Key::Backspace, egui::Modifiers::NONE);
    assert!(is_visible(&app, "Any number is fine"));
    click(&mut app, "Start");
    assert!(take_sent::<StartNewGameCommand>(&mut app).is_empty());
}

fn type_seed(app: &mut App, text: &str) {
    let seed = start(app).seed;
    click(app, &seed.to_string());
    press_key_with(app, egui::Key::A, egui::Modifiers::COMMAND);
    send_event(app, egui::Event::Text(text.into()));
    run_ticks(app, 5);
}

fn press_key_with(app: &mut App, key: egui::Key, modifiers: egui::Modifiers) {
    for pressed in [true, false] {
        send_event(
            app,
            egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            },
        );
        run_ticks(app, 2);
    }
}

/// Clicks somewhere on a slider, zero being its left and one being its right end.
fn click_slider(app: &mut App, row: &str, column: usize, position: f32) {
    let y = find_text(app, row).center().y;
    let slider = find_slider(app, row, column);
    click_at(app, egui::pos2(egui::lerp(slider, position), y));
}

/// The value of a slider is right next to it, inside of a box with a fixed minimum size.
fn find_slider(app: &App, row: &str, column: usize) -> RangeInclusive<f32> {
    let row = find_text(app, row);
    let find_in_row = |text: &str| -> Vec<egui::Rect> {
        let mut result = find_all(app, text);
        result.retain(|x| x.left() > row.right() && (x.center().y - row.center().y).abs() < 3.0);
        result
    };
    let mut texts = visible_text(app);
    texts.retain(|x| x.parse::<u32>().is_ok());
    texts.sort();
    texts.dedup();
    let mut values: Vec<_> = texts.into_iter().flat_map(find_in_row).collect();
    values.sort_by(|a, b| a.left().total_cmp(&b.left()));

    let number = values[column];
    let mut units = find_in_row(" %").into_iter();
    let unit = units.find(|x| (0.0..5.0).contains(&(x.left() - number.right())));
    let value = unit.map_or(number, |x| number.union(x));

    let style = egui::Style::default().spacing;
    let box_width = (value.width() + 2.0 * style.button_padding.x).max(style.interact_size.x);
    let right = value.center().x - box_width / 2.0 - style.item_spacing.x;
    // Clicks next to the end are fine, the slider won't go any further than that
    right - style.slider_width + 1.0..=right - 1.0
}

fn ships(settings: &NewGameSettings, kind: StartingShip) -> u32 {
    let mut ships = settings.base.ships.iter();
    ships.find(|x| x.0 == kind).unwrap().1
}

fn stations(settings: &NewGameSettings, kind: StartingStation) -> u32 {
    let mut stations = settings.base.stations.iter();
    stations.find(|x| x.0 == kind).unwrap().1
}

#[rstest]
#[case("Asteroid belts", 0, |x: &NewGameSettings| x.map.belt_frequency.0.0, [0, 100])]
#[case("Gate frequency", 0, |x: &NewGameSettings| x.map.gate_frequency.0.0, [0, 100])]
#[case("Gate cost", 0, |x: &NewGameSettings| x.map.gate_cost.0, [10, 1000])]
#[case("Iron Ore", 0, |x: &NewGameSettings| x.map.ore(IRON_ORE_ITEM_ID).frequency.0, [25, 200])]
#[case("Iron Ore", 1, |x: &NewGameSettings| x.map.ore(IRON_ORE_ITEM_ID).density.0, [25, 200])]
#[case("Iron Ore", 2, |x: &NewGameSettings| x.map.ore(IRON_ORE_ITEM_ID).richness.0, [25, 200])]
#[case("Trader", 0, |x: &NewGameSettings| ships(x, StartingShip::Trader), [0, 1000])]
#[case("Builder", 0, |x: &NewGameSettings| ships(x, StartingShip::Builder), [0, 1000])]
#[case("Solar Farm", 0, |x: &NewGameSettings| stations(x, StartingStation::SolarFarm), [0, MAX_STATIONS_PER_KIND])]
fn every_slider_changes_a_single_setting(
    #[case] row: &str,
    #[case] column: usize,
    #[case] read: fn(&NewGameSettings) -> u32,
    #[case] range: [u32; 2],
) {
    let mut app = open_menu();
    let before = start(&mut app);
    for (position, expected) in [0.0, 1.0].into_iter().zip(range) {
        click_slider(&mut app, row, column, position);
        let settings = start(&mut app);
        assert_eq!(expected, read(&settings));

        let map = format!("{:?}{:?}", settings.map, settings.base);
        let map_before = format!("{:?}{:?}", before.map, before.base);
        let count = |x: &str, y: &str| {
            let numbers = |x: &str| -> Vec<String> {
                let numbers = x.split(|x: char| !x.is_ascii_digit());
                numbers.map(String::from).collect()
            };
            let (x, y) = (numbers(x), numbers(y));
            assert_eq!(x.len(), y.len());
            x.into_iter().zip(y).filter(|(x, y)| x != y).count()
        };
        // Some of them already are at one end of the slider
        let changes = usize::from(expected != read(&before));
        assert_eq!(changes, count(&map, &map_before));
    }
}

#[test]
fn clusters_never_get_smaller_than_their_minimum() {
    let mut app = open_menu();
    let sizes = |app: &mut App| {
        let clusters = start(app).map.clusters;
        (clusters.min_size, clusters.max_size)
    };
    assert_eq!((3, 6), sizes(&mut app));
    assert!(is_visible(&app, "3 to 6 sectors"));

    click_slider(&mut app, "Minimum cluster size", 0, 0.0);
    assert_eq!((2, 6), sizes(&mut app));
    click_slider(&mut app, "Maximum cluster size", 0, 1.0);
    assert_eq!((2, 8), sizes(&mut app));

    // The other one follows if there's no other way
    click_slider(&mut app, "Minimum cluster size", 0, 1.0);
    assert_eq!((8, 8), sizes(&mut app));
    assert!(is_visible(&app, "Always 8 sectors"));
    click_slider(&mut app, "Maximum cluster size", 0, 0.0);
    assert_eq!((2, 2), sizes(&mut app));
}

fn paste(app: &mut App, text: &str) {
    send_event(app, egui::Event::Paste(text.into()));
    run_ticks(app, 5);
}

#[test]
fn settings_can_be_shared() {
    let mut app = open_menu();
    let asteroids = app.world().resource::<AsteroidManifest>();
    let mut expected = NewGameSettings {
        seed: 1234,
        map: MapPreset::Sparse.settings(asteroids),
        ..Default::default()
    };
    expected.base.ships[0].1 = 123;
    expected.base.stations[0].1 = 0;
    let text = export_settings(&expected);
    let before = start(&mut app);

    click(&mut app, "Paste another one here");
    paste(&mut app, &text[..20]);
    assert!(is_visible(
        &app,
        "It has to start with >>> and end with <<<"
    ));
    assert_eq!(before, start(&mut app));

    // It's fine to paste the rest of it later on
    click(&mut app, &text[..20]);
    press_key_with(&mut app, egui::Key::End, egui::Modifiers::NONE);
    paste(&mut app, &text[20..]);
    assert!(is_visible(&app, "Imported"));
    assert!(is_visible(&app, "1234"));
    assert_eq!(expected, start(&mut app));

    // And back again
    click(&mut app, "Copy");
    let copied = &app.world().resource::<CopiedText>().0;
    assert_eq!(Some(&text), copied.as_ref());
}

/// Asteroid fields, star systems and empty sectors.
fn sector_shares(app: &mut App) -> [u32; 3] {
    let sectors = start(app).map.sectors;
    [sectors.asteroid_fields, sectors.star_systems, sectors.empty]
}

#[test]
fn kinds_of_sectors_always_add_up() {
    let mut app = open_menu();
    assert_eq!([60, 0, 40], sector_shares(&mut app));
    click_slider(&mut app, "Star systems", 0, 1.0);
    assert_eq!([0, 100, 0], sector_shares(&mut app));
    click_slider(&mut app, "Star systems", 0, 0.0);
    assert_eq!([60, 0, 40], sector_shares(&mut app));
    click_slider(&mut app, "Empty sectors", 0, 1.0);
    assert_eq!([0, 0, 100], sector_shares(&mut app));

    // As long as it's still the same slider, nobody forgets that there used to be a lot more asteroid fields
    click_slider(&mut app, "Empty sectors", 0, 0.0);
    assert_eq!([80, 20, 0], sector_shares(&mut app));

    // Another preset doesn't have anything to do with what somebody changed before
    click(&mut app, "Rich");
    assert_eq!([80, 10, 10], sector_shares(&mut app));
    click_slider(&mut app, "Empty sectors", 0, 0.0);
    assert_eq!([85, 15, 0], sector_shares(&mut app));
}

/// All sectors that are a part of the preview, but not those in the background.
fn sectors_in_preview(app: &App) -> Vec<egui::Pos2> {
    let Some(text) = find_preview_text(app) else {
        return Vec::new();
    };
    let bubbles = &app.world().resource::<VisibleBubbles>().0;
    // Those in the background are drawn first
    let mut bubbles = bubbles.iter().rev().copied();
    let mut result = Vec::new();
    while let Some(position) = bubbles.next()
        && result
            .last()
            .is_none_or(|x: &egui::Pos2| x.distance(position) < 1500.0)
    {
        result.push(position);
    }
    result.retain(|x| x.x > text.left() - 50.0);
    result
}

fn find_preview_text(app: &App) -> Option<egui::Rect> {
    let mut text = visible_text(app).into_iter();
    let text = text.find(|x| x.starts_with(PREVIEW_TEXT))?;
    Some(find_text(app, text))
}

#[test]
fn the_preview_is_folded_in_until_somebody_wants_to_see_it() {
    let mut app = open_menu();
    for _ in 0..2 {
        assert!(find_preview_text(&app).is_none());
        click(&mut app, "Show Preview");
        assert!(find_preview_text(&app).is_some());
        assert!(sectors_in_preview(&app).len() > 20);
        click(&mut app, "Hide Preview");
    }
}

#[test]
fn the_preview_can_not_be_moved() {
    let mut app = open_menu();
    click(&mut app, "Show Preview");
    let before = sectors_in_preview(&app);
    let start = before[before.len() / 2];
    move_mouse(&mut app, start);
    press_mouse_button(&mut app, start, true);
    let end = start + egui::vec2(100.0, 50.0);
    move_mouse(&mut app, end);
    press_mouse_button(&mut app, end, false);
    run_ticks(&mut app, 5);
    assert_eq!(before, sectors_in_preview(&app));
}

#[test]
fn the_preview_follows_the_settings() {
    let mut app = open_menu();
    type_seed(&mut app, "42");
    click(&mut app, "Show Preview");
    let all = ["Asteroid fields", "Star systems", "Empty sectors"];
    // As close as possible to the corner of the preview, because that's far away from the start
    let corner = find_preview_text(&app).unwrap().left_top() + egui::vec2(40.0, -40.0);
    let mut sectors = sectors_in_preview(&app);
    sectors.sort_by(|a, b| a.distance(corner).total_cmp(&b.distance(corner)));
    // The largest sector of every cluster is always a star system, no matter what
    let mut sectors = sectors.into_iter();
    let position = sectors.find(|x| !tooltip_at(&mut app, *x).starts_with("Star system"));
    let position = position.unwrap();
    for (row, expected) in all
        .iter()
        .zip(["Asteroid field", "Star system", "Empty sector"])
    {
        click_slider(&mut app, row, 0, 1.0);
        let tooltip = tooltip_at(&mut app, position);
        assert!(tooltip.starts_with(expected), "{tooltip}");
        // Star systems might have an asteroid belt
        if row != &all[1] {
            assert_eq!(row == &all[0], tooltip.contains("asteroids with"));
        }
    }
}

/// Describes a sector of the preview.
fn tooltip_at(app: &mut App, position: egui::Pos2) -> String {
    move_mouse(app, position);
    // Tooltips only appear if the mouse doesn't move
    run_ticks(app, 20);
    let text = visible_text(app);
    let mut tooltips = text
        .iter()
        .filter(|x| x.contains("gate") && x.contains('\n'));
    tooltips.next().unwrap().to_string()
}

/// Otherwise, there'd be no way to start the game.
#[rstest]
#[case::default(1280.0, 720.0)]
#[case::small(1000.0, 400.0)]
#[case::large(3840.0, 2160.0)]
fn everything_important_fits_into_the_window(#[case] width: f32, #[case] height: f32) {
    let mut app = open_menu();
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
    set_window_size(&mut app, window);
    for button in ["Show Preview", "Hide Preview"] {
        assert!(window.contains_rect(find_text(&app, "Start")));
        assert!(window.contains_rect(find_text(&app, button)));
        if let Some(text) = find_preview_text(&app) {
            assert!(window.contains_rect(text));
            assert!(sectors_in_preview(&app).len() > 5);
        }
        click(&mut app, button);
    }
}
