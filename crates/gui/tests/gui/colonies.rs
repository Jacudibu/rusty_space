//! Planets, and whoever has settled on them.

use crate::*;
use common::components::FoundingDeadline;
use common::components::celestials::Celestial;
use hexx::Hex;

const FREE_PLANET: &str = "Free Planet";
const NEUTRAL_PLANET: &str = "Neutral Planet";
const NEW_COLONY: &str = "New Colony";
const FINISHED_COLONY: &str = "Finished Colony";

fn create_planet(name: &str, x: f32) -> SectorCelestialBuilder {
    let ores = vec![IRON_ORE_ITEM_ID];
    let kind = CelestialKindSaveData::Terrestrial { ores };
    let mut planet = SectorCelestialBuilder::new(kind, Vec2::new(x, 0.0));
    planet.name = name.to_string();
    planet
}

/// All planets have the same name as their colony.
fn create_universe() -> App {
    create_app_with(
        |_| {},
        |universe, player| {
            let our_planets = [
                (FREE_PLANET, 0.0),
                (NEW_COLONY, 200.0),
                (FINISHED_COLONY, 400.0),
            ];
            let sector = universe.sectors.add(RIGHT_SECTOR).with_owner(player);
            for (name, x) in our_planets {
                let planet = create_planet(name, x);
                let id = planet.id;
                sector.with_celestial(planet);
                if name != FREE_PLANET {
                    let station = universe.stations.add(right(x, 0.0), name, player);
                    match name {
                        NEW_COLONY => station.with_new_colony(id),
                        _ => station.with_colony(id).with_production(
                            1,
                            building("solar_power_plant"),
                            RecipeId::from_name("energy_cells_recipe_solar_power_plant"),
                        ),
                    };
                }
            }
            let neutral = universe.sectors.add(Hex::new(0, 5));
            neutral.with_celestial(create_planet(NEUTRAL_PLANET, 0.0));
        },
    )
}

fn building(name: &str) -> PlanetBuildingId {
    PlanetBuildingId::from_name(name)
}

fn change_buildings(app: &mut App) {
    select_planet(app, FINISHED_COLONY);
    click(app, "Change Buildings");
}

/// Where something is within the row of a building.
fn find_in_building_row(app: &App, name: &str, text: &str) -> egui::Pos2 {
    let row = find_text(app, name).center().y;
    let mut found = find_all(app, text).into_iter();
    let found = found.find(|x| (x.center().y - row).abs() < 8.0);
    let found = found.unwrap_or_else(|| panic!("There's no {text} next to {name}"));
    found.center()
}

fn click_in_building_row(app: &mut App, name: &str, text: &str) {
    let position = find_in_building_row(app, name, text);
    click_at(app, position);
}

fn select_planet(app: &mut App, name: &str) -> Entity {
    let world = app.world_mut();
    let mut planets = world.query_filtered::<(Entity, &Name), With<Celestial>>();
    let mut planets = planets.iter(world).filter(|(_, x)| x.as_str() == name);
    let (planet, _) = planets.next().unwrap();
    app.world_mut()
        .entity_mut(planet)
        .insert(EntityIsSelected {});
    run_ticks(app, 5);
    planet
}

#[test]
fn colonies_can_be_founded_on_free_planets() {
    let mut app = create_universe();
    let planet = select_planet(&mut app, FREE_PLANET);
    assert!(!is_visible(&app, "Colony of"));
    click(&mut app, "Found Colony");
    let planet = get::<Celestial>(&app, planet).id;
    let expected = PlayerCommand::FoundColony { planet };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn nobody_can_settle_in_neutral_sectors() {
    let mut app = create_universe();
    select_planet(&mut app, NEUTRAL_PLANET);
    click(&mut app, "Found Colony");
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn new_colonies_tell_how_much_time_is_left() {
    let mut app = create_universe();
    // There's no simulation in here
    let site = single::<FoundingDeadline>(&mut app);
    app.world_mut().entity_mut(site).insert(FoundingDeadline {
        construction: Some(299_001.into()),
        missing_items: 65,
    });
    let planet = select_planet(&mut app, NEW_COLONY);
    assert!(is_visible(&app, "Colony of"));
    assert!(is_visible(&app, "Under construction (25 %)"));
    assert!(is_visible(&app, "Construction has to continue within 4:"));
    assert!(!is_visible(&app, "Found Colony"));
    assert!(!is_visible(&app, "Change Buildings"));
    deselect(&mut app, planet);
}

#[test]
fn details_of_planets_include_their_colony() {
    let mut app = create_universe();
    select_planet(&mut app, FINISHED_COLONY);
    for text in ["Colony of", "Ores: Iron Ore", "Surface: ", "0 / 20"] {
        assert!(is_visible(&app, text), "{text}");
    }
    click(&mut app, "Buildings");
    find_text(&app, "1x Spaceport");
    assert!(!is_visible(&app, "Under construction"));
    assert!(!is_visible(&app, "Found Colony"));
}

#[test]
fn buildings_are_changed_all_at_once() {
    let mut app = create_universe();
    set_paused(&mut app, true);
    change_buildings(&mut app);
    assert!(is_visible(&app, "2 buildings"));
    assert!(is_visible(&app, "Energy / Minute"));

    click(&mut app, "+ Add Building");
    click(&mut app, "Iron Ore Mine");
    find_in_building_row(&app, "Iron Ore Mine", "0");
    click_in_building_row(&mut app, "Iron Ore Mine", "+");
    find_in_building_row(&app, "Iron Ore Mine", "0 ➡ 1");
    find_in_building_row(&app, "Iron Ore Mine", "−6");
    // 20 % more than usual, because there are already two of them, and it's an ice planet
    assert!(is_visible(&app, "48 x Steel Beams"));
    assert!(is_visible(&app, "12 x Composites"));
    assert!(!is_visible(&app, "The generator needs"));
    assert!(is_visible(&app, "−6"));
    assert!(take_commands(&mut app).is_empty());

    click(&mut app, "Apply 1 change");
    let mine = building("iron_ore_mine");
    let world = app.world_mut();
    let mut stations = world.query::<(&Name, &Station)>();
    let mut stations = stations.iter(world);
    let colony = stations.find(|(name, _)| name.as_str() == FINISHED_COLONY);
    let expected = PlayerCommand::ChangeModules {
        station: colony.unwrap().1.id,
        changes: ModuleChanges {
            amounts: [(ConstructableModuleId::PlanetBuilding(mine), 1)].into(),
            build_order: vec![ConstructableModuleId::PlanetBuilding(mine)],
            cancelled: Default::default(),
        },
    };
    assert_eq!(vec![expected], take_commands(&mut app));
}

#[test]
fn buildings_tell_why_they_do_not_work_here() {
    let mut app = create_universe();
    change_buildings(&mut app);
    click(&mut app, "+ Add Building");
    for text in ["None of it on this planet", "Only on ocean planets"] {
        assert!(is_visible(&app, text), "{text}");
    }
    let y = |text| find_text(&app, text).center().y;
    assert!(y("Resource Extraction") < y("Ice Mine"));
    assert!(y("Ice Mine") < y("Oil Power Plant"));
    click(&mut app, "Copper Ore Mine");
    click(&mut app, CLOSE);
    assert!(take_commands(&mut app).is_empty());
}

#[test]
fn colonies_keep_a_spaceport() {
    let mut app = create_universe();
    change_buildings(&mut app);
    click_in_building_row(&mut app, "Spaceport", "−");
    let button = find_in_building_row(&app, "Spaceport", "−");
    move_mouse(&mut app, button + egui::vec2(1.0, 0.0));
    run_ticks(&mut app, 10);
    assert!(is_visible(&app, "Colonies need to keep a spaceport"));
}

#[test]
fn costs_are_shown_before_building_anything() {
    let mut app = create_universe();
    change_buildings(&mut app);
    let button = find_in_building_row(&app, "Storage", "+");
    move_mouse(&mut app, button + egui::vec2(1.0, 0.0));
    run_ticks(&mut app, 10);
    assert!(is_visible(&app, "48 x Steel Beams"));
    assert!(is_visible(&app, "Takes 1:00"));
}

#[test]
fn icons_of_planets_can_be_changed() {
    let mut app = create_universe();
    change_buildings(&mut app);
    click(&mut app, "Change Icon");
    assert!(is_visible(&app, "Planet Icon"));
    assert!(is_visible(&app, "Automatic: whatever the colony sells"));
}

#[test]
fn planets_can_be_renamed() {
    let mut app = create_universe();
    set_paused(&mut app, true);
    change_buildings(&mut app);
    // There might be other texts with the same name behind the window
    let amount = find_text(&app, "2 buildings");
    let mut names = find_all(&app, FINISHED_COLONY).into_iter();
    let name = names.find(|x| (x.center().y - amount.center().y).abs() < 8.0);
    click_at(
        &mut app,
        name.unwrap().right_center() - egui::vec2(1.0, 0.0),
    );
    send_event(&mut app, egui::Event::Text("!".into()));
    run_ticks(&mut app, 2);
    click(&mut app, "Apply 1 change");
    let commands = take_commands(&mut app);
    let [PlayerCommand::RenameStation { name, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    assert_eq!("Finished Colony!", name);
    assert!(!is_visible(&app, "Apply "));
}

/// Otherwise, everything would move around while somebody adds several of them.
#[test]
fn all_buildings_stay_in_the_list() {
    let mut app = create_universe();
    change_buildings(&mut app);
    click(&mut app, "+ Add Building");
    // The popup itself moves, because it's below the table
    let position =
        |app: &App| find_text(app, "Ice Mine").min - find_text(app, "Resource Extraction").min;
    let before = position(&app);
    assert!(is_visible(&app, "Solar Power Plant"));
    click(&mut app, "Iron Ore Mine");
    click(&mut app, "+ Add Building");
    assert_eq!(before, position(&app));
    assert!(is_visible(&app, "Already in the table"));
}
