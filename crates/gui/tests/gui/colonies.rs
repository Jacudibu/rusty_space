//! Planets, and whoever has settled on them.

use crate::*;
use common::components::FoundingDeadlines;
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
                        _ => station.with_colony(id),
                    };
                }
            }
            let neutral = universe.sectors.add(Hex::new(0, 5));
            neutral.with_celestial(create_planet(NEUTRAL_PLANET, 0.0));
        },
    )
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
    let site = single::<FoundingDeadlines>(&mut app);
    app.world_mut().entity_mut(site).insert(FoundingDeadlines {
        delivery: Some(299_001.into()),
        construction: None,
        missing_items: 65,
    });
    let planet = select_planet(&mut app, NEW_COLONY);
    assert!(is_visible(&app, "Colony of"));
    assert!(is_visible(&app, "Under construction (25 %)"));
    assert!(is_visible(&app, "Next delivery needed within 4:"));
    assert!(!is_visible(&app, "Construction has to continue within"));
    assert!(!is_visible(&app, "Found Colony"));
    assert!(!is_visible(&app, "Change Modules"));
    deselect(&mut app, planet);
}

#[test]
fn details_of_planets_include_their_colony() {
    let mut app = create_universe();
    select_planet(&mut app, FINISHED_COLONY);
    for text in [
        "Colony of",
        "Ores: Iron Ore",
        "Docking Bay (0/20)",
        "1x Spaceport",
    ] {
        assert!(is_visible(&app, text), "{text}");
    }
    assert!(!is_visible(&app, "Under construction"));
    assert!(!is_visible(&app, "Found Colony"));
}
