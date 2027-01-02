//! A single solar system with every kind of planet, stations for everything they need, and lots of ships. That's a good
//! place to try out colonies, without having to build up an economy first. It's always the same one.

use crate::settings::Settings;
use bevy::prelude::{Vec2, World};
use common::constants::ASTEROID_BELT_WIDTHS;
use common::session_data::StartingTemplates;
use common::simulation_time::SimulationTimestamp;
use common::types::belt_area::BeltArea;
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_layout::MapLayout;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    PersistentAsteroidId, PersistentCelestialId, PersistentFactionId,
};
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AsteroidDataId, AsteroidManifest, COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, Constructable,
    DockingModuleManifest, ENERGY_CELL_ITEM_ID, HELIUM_ITEM_ID, HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID,
    Id, ItemId, METHANE_ITEM_ID, Manifest, PlanetBuildingId, PlanetBuildingManifest,
    ProductionModuleId, ProductionModuleManifest, RecipeId, RecipeManifest, ShipyardModuleManifest,
    StorageModuleManifest,
};
use hexx::Hex;
use map_generation::ORBITS;
use new_game::create_session;
use persistence::data::{
    AutoMineStateSaveData, CelestialKindSaveData, SectorSaveData, ShipBehaviorSaveData,
    ShipSaveData, StationSaveData, UniverseSaveData,
};
use std::collections::BTreeMap;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::{
    RandomAsteroids, SectorBuilder, create_random_asteroid_belt,
};
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::StationBuilder;

const SECTOR: Hex = Hex::ZERO;
/// There's no other sector that could be in the way.
const SIZE: SectorSize = SectorSize::LARGEST;

const LITHIUM: ItemId = ItemId::from_name("lithium_item");

/// A bit heavier than the sun, so there's one kind of planet on each of the inner orbits.
const STAR_MASS: (u32, u8) = (1, 28);

const LAVA_ORBIT: f32 = ORBITS[0];
const DESERT_ORBIT: f32 = ORBITS[1];
const OCEAN_ORBIT: f32 = ORBITS[2];
const ICE_ORBIT: f32 = ORBITS[3];
/// The asteroid belt takes up all the space in between.
const OUTERMOST_ORBIT: f32 = ORBITS[6];

/// What the colony on the ocean planet already has, on top of its spaceport.
const OCEAN_BUILDINGS: [&str; 5] = [
    "copper_ore_mine",
    "farm",
    "meal_factory",
    "pump",
    "solar_power_plant",
];
/// There's no lithium in space, so nobody would be able to make any batteries without this colony.
const DESERT_BUILDINGS: [&str; 2] = ["lithium_mine", "solar_power_plant"];

const GASES: [ItemId; 3] = [HYDROGEN_ITEM_ID, METHANE_ITEM_ID, HELIUM_ITEM_ID];

/// In between the ice planet and the asteroid belt.
const SHIPS_START_AT: f32 = 575.0;

const DOCKING_MODULES: u32 = 2;
const MODULES_PER_STATION: u32 = 2;
/// Everyone else needs them.
const SOLAR_PANELS: u32 = 10;

fn on_orbit(radius: f32, angle: f32) -> Vec2 {
    PolarCoordinates::new(radius, angle).to_cartesian()
}

fn ocean_position() -> Vec2 {
    on_orbit(OCEAN_ORBIT, 0.0)
}

fn desert_position() -> Vec2 {
    on_orbit(DESERT_ORBIT, 150.0)
}

/// The planets that already have a colony.
struct ColonizedPlanets {
    ocean: PersistentCelestialId,
    desert: PersistentCelestialId,
}

pub fn create(world: &World, settings: &Settings) -> UniverseSaveData {
    let faction = PersistentFactionId::next();
    let seed = UniverseSeed::from_seed(42);
    let planets = ColonizedPlanets {
        ocean: PersistentCelestialId::next(),
        desert: PersistentCelestialId::next(),
    };
    let sector = create_sector(world, settings, faction, &seed, &planets);
    let stations = create_stations(world, settings, faction, &planets);
    let ships = create_ships(world, settings, faction);

    UniverseSaveData {
        session: create_session(world, faction, seed, MapSettings::default()),
        sectors: vec![sector],
        gate_pairs: Vec::new(),
        // There's nowhere else to go
        unexplored_gates: Vec::new(),
        evil_gates: Vec::new(),
        stations,
        ships,
        cargo_crates: Vec::new(),
        wrecks: Vec::new(),
    }
}

fn create_sector(
    world: &World,
    settings: &Settings,
    faction: PersistentFactionId,
    seed: &UniverseSeed,
    planets: &ColonizedPlanets,
) -> SectorSaveData {
    let mut sectors = SectorBuilder::default();
    let sector = sectors.add(SECTOR).with_size(SIZE).with_owner(faction);

    let (mass, fraction) = STAR_MASS;
    let mass = CelestialMass::SolarMass(SolarMass::from_solar_mass(mass, fraction));
    let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO);
    sector.with_celestial(star.with_mass(mass));

    let new_id = PersistentCelestialId::next;
    for (id, name, position, ores) in [
        (
            new_id(),
            "Lava Planet",
            on_orbit(LAVA_ORBIT, 60.0),
            vec![IRON_ORE_ITEM_ID, LITHIUM],
        ),
        (
            planets.desert,
            "Desert Planet",
            desert_position(),
            vec![CRYSTAL_ORE_ITEM_ID, LITHIUM],
        ),
        (
            planets.ocean,
            "Ocean Planet",
            ocean_position(),
            vec![IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID],
        ),
        (
            new_id(),
            "Ice Planet",
            on_orbit(ICE_ORBIT, 220.0),
            vec![CRYSTAL_ORE_ITEM_ID],
        ),
    ] {
        let kind = CelestialKindSaveData::Terrestrial { ores };
        let mut planet = SectorCelestialBuilder::with_id(id, kind, position);
        planet.name = name.into();
        sector.with_celestial(planet);
    }

    let gases = CelestialKindSaveData::GasGiant {
        resources: GASES.to_vec(),
    };
    let mut gas_giant = SectorCelestialBuilder::new(gases, on_orbit(OUTERMOST_ORBIT, 20.0))
        .with_mass(CelestialMass::EarthMass(EarthMass::from_earth_mass(318, 0)));
    gas_giant.name = "Gas Giant".into();
    sector.with_celestial(gas_giant);
    sector.with_generator_at(on_orbit(OUTERMOST_ORBIT, 200.0));

    let kinds = asteroid_kinds(world);
    let amount = settings.asteroids_per_sector / kinds.len() as u32;
    let amounts: Vec<_> = kinds.into_iter().map(|(id, _)| (id, amount)).collect();
    let area = BeltArea {
        orbit_radius: (ICE_ORBIT + OUTERMOST_ORBIT) / 2.0,
        width: *ASTEROID_BELT_WIDTHS.end(),
    };
    let asteroids = RandomAsteroids {
        sector: SECTOR,
        size: SIZE,
        amounts: &amounts,
        now: SimulationTimestamp::MIN,
        seed,
        settings: &MapSettings::default(),
        map_layout: &MapLayout::default(),
        manifest: world.resource(),
    };
    let belt = create_random_asteroid_belt(area, &asteroids, PersistentAsteroidId::next);
    sector.with_asteroid_belt(belt);

    sectors.build().data.remove(0)
}

/// All of them, together with the ore inside.
fn asteroid_kinds(world: &World) -> Vec<(AsteroidDataId, ItemId)> {
    let manifest = world.resource::<AsteroidManifest>();
    let mut result: Vec<_> = manifest.iter().map(|(id, x)| (*id, x.material)).collect();
    result.sort();
    result
}

/// The best version of something that only differs by its tier.
fn most_advanced<T: Constructable>(manifest: &Manifest<T>) -> Id<T> {
    let best = manifest.iter().max_by_key(|(id, x)| (x.tier(), **id));
    *best.expect("There's at least one of everything").0
}

/// The best module for everything that can be produced in space.
fn all_products(world: &World) -> BTreeMap<ItemId, (ProductionModuleId, RecipeId)> {
    let recipes = world.resource::<RecipeManifest>();
    let modules = world.resource::<ProductionModuleManifest>();
    let mut modules: Vec<_> = modules.iter().collect();
    modules.sort_by_key(|(id, x)| (x.tier(), **id));
    let modules = modules.into_iter().flat_map(|(id, module)| {
        let recipe = module.available_recipes.iter();
        recipe.map(|recipe| (*id, *recipe))
    });
    // Better ones replace the others
    modules
        .flat_map(|(id, recipe)| {
            let output = recipes[recipe].output.iter();
            output.map(move |x| (x.item_id, (id, recipe)))
        })
        .collect()
}

/// One station for each product, a shipyard, and the colonies.
fn create_stations(
    world: &World,
    settings: &Settings,
    faction: PersistentFactionId,
    planets: &ColonizedPlanets,
) -> Vec<StationSaveData> {
    let storage = most_advanced(world.resource::<StorageModuleManifest>());
    let docking = most_advanced(world.resource::<DockingModuleManifest>());
    let shipyard = most_advanced(world.resource::<ShipyardModuleManifest>());
    let modules = world.resource::<ProductionModuleManifest>();

    // There's some space left for the planets, and for whatever players want to build
    let positions = [
        (DESERT_ORBIT, 210.0, 60.0, 5),
        (OCEAN_ORBIT, 20.0, 40.0, 8),
        (ICE_ORBIT, 260.0, 40.0, 8),
        // On both sides of the gas giant
        (OUTERMOST_ORBIT, 220.0, 20.0, 8),
        (OUTERMOST_ORBIT, 40.0, 20.0, 8),
    ];
    let mut positions = positions
        .into_iter()
        .flat_map(|(orbit, first_angle, step, amount)| {
            (0..amount).map(move |i| on_orbit(orbit, first_angle + step * i as f32))
        });
    let mut next_position = || {
        positions
            .next()
            .expect("There's enough space for all of them")
    };

    let mut result = StationBuilder::default();
    let position = LocalHexPosition::new(SECTOR, next_position());
    result
        .add(position, "Shipyard", faction)
        .with_storage(settings.storage_modules, storage)
        .with_docking(DOCKING_MODULES, docking)
        .with_shipyard(MODULES_PER_STATION, shipyard);

    for (product, (module, recipe)) in all_products(world) {
        // Solar panels should be as close to the star as possible
        let (position, amount) = if product == ENERGY_CELL_ITEM_ID {
            (on_orbit(LAVA_ORBIT, 240.0), SOLAR_PANELS)
        } else {
            (next_position(), MODULES_PER_STATION)
        };
        let position = LocalHexPosition::new(SECTOR, position);
        result
            .add(position, &modules[module].name, faction)
            .with_storage(settings.storage_modules, storage)
            .with_docking(DOCKING_MODULES, docking)
            .with_production(amount, module, recipe);
    }

    let all_buildings = world.resource::<PlanetBuildingManifest>();
    for (planet, name, position, buildings) in [
        (
            planets.ocean,
            "Ocean Planet",
            ocean_position(),
            OCEAN_BUILDINGS.as_slice(),
        ),
        (
            planets.desert,
            "Desert Planet",
            desert_position(),
            &DESERT_BUILDINGS,
        ),
    ] {
        let position = LocalHexPosition::new(SECTOR, position);
        let colony = result.add(position, name, faction).with_colony(planet);
        for building in buildings {
            let id = PlanetBuildingId::from_name(building);
            let recipe = all_buildings[id].kind.recipe();
            colony.with_production(1, id, *recipe.expect("All of these produce something"));
        }
    }

    result.build().data
}

/// All of them start on a circle, spread out evenly.
fn create_ships(
    world: &World,
    settings: &Settings,
    faction: PersistentFactionId,
) -> Vec<ShipSaveData> {
    let templates = StartingTemplates::of(faction);
    let trade = ShipBehaviorSaveData::AutoTrade;
    let construct = ShipBehaviorSaveData::AutoConstruct;
    let state = AutoMineStateSaveData::Mining;
    let mut groups = vec![
        (
            settings.trade_ships,
            templates.transporter,
            trade,
            "Trade Ship",
        ),
        (
            settings.construction_ships,
            templates.builder,
            construct,
            "Construction Ship",
        ),
    ];
    for (_, mined_ore) in asteroid_kinds(world) {
        let behavior = ShipBehaviorSaveData::AutoMine { mined_ore, state };
        groups.push((
            settings.mining_ships,
            templates.miner,
            behavior,
            "Mining Ship",
        ));
    }
    for harvested_gas in GASES {
        let behavior = ShipBehaviorSaveData::AutoHarvest {
            harvested_gas,
            state,
        };
        groups.push((
            settings.harvesting_ships,
            templates.harvester,
            behavior,
            "Harvesting Ship",
        ));
    }

    let mut builder = ShipBuilder::default();
    for (amount, template, behavior, name) in groups {
        for i in 0..amount {
            let angle = 360.0 * i as f32 / amount as f32;
            builder.add(
                template,
                LocalHexPosition::new(SECTOR, on_orbit(SHIPS_START_AT, angle)),
                angle.to_radians(),
                format!("{name} {i}"),
                behavior,
                faction,
            );
        }
    }
    builder.build().data
}

#[cfg(test)]
mod test {
    use super::*;
    use common::components::{Climate, NearbyStar, SelectableEntity};
    use common::constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
    use game_data::{GameData, PlanetClimateManifest};
    use std::collections::BTreeSet;
    use std::path::Path;

    fn create_universe() -> (World, UniverseSaveData) {
        let mut world = World::new();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data");
        GameData::load(&data, &mut world).unwrap();
        let universe = create(&world, &Settings::test_colonies());
        (world, universe)
    }

    #[test]
    fn there_is_one_planet_of_every_kind() {
        let (world, universe) = create_universe();
        let celestials = universe.sectors[0].features.celestials.as_ref().unwrap();
        let mut found = Vec::new();
        for planet in &celestials.celestials {
            let CelestialKindSaveData::Terrestrial { ores } = &planet.kind else {
                continue;
            };
            let climate = Climate::new(Some(NearbyStar {
                mass: celestials.center_mass,
                distance: planet.local_position.length(),
            }));
            // Same rules as for random maps
            let rules = &world.resource::<PlanetClimateManifest>()[climate.id()];
            assert!((1..=2).contains(&ores.len()));
            assert!(rules.guaranteed_ores.iter().all(|x| ores.contains(x)));
            let is_possible =
                |x| rules.guaranteed_ores.contains(x) || rules.possible_ores.contains(x);
            assert!(ores.iter().all(is_possible));
            let name = format!("{} Planet", climate.kind_of_planet());
            assert_eq!(name.to_lowercase(), planet.name.to_lowercase());
            found.push(climate);
        }
        assert_eq!(Climate::ALL.to_vec(), found);
    }

    /// Otherwise, players would need to wait for something that nobody is ever going to deliver.
    #[test]
    fn stations_and_colonies_have_everything_they_need() {
        let (world, universe) = create_universe();
        let recipes = world.resource::<RecipeManifest>();
        let mut produced: BTreeSet<ItemId> =
            asteroid_kinds(&world).into_iter().map(|x| x.1).collect();
        produced.extend(GASES);
        let mut needed = BTreeSet::new();
        for station in &universe.stations {
            for module in station.production_modules.iter().flat_map(|x| &x.modules) {
                let recipe = &recipes[module.queued_recipes[0].recipe];
                produced.extend(recipe.output.iter().map(|x| x.item_id));
                needed.extend(recipe.input.iter().map(|x| x.item_id));
            }
        }
        for (_, building) in world.resource::<PlanetBuildingManifest>().iter() {
            let materials = &building.constructable_data.required_materials;
            needed.extend(materials.iter().map(|x| x.item_id));
        }
        for (_, climate) in world.resource::<PlanetClimateManifest>().iter() {
            needed.extend(climate.additional_materials.iter().map(|x| x.item_id));
        }
        let missing: Vec<_> = needed.difference(&produced).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn nothing_overlaps() {
        let (_, universe) = create_universe();
        let sector = &universe.sectors[0];
        let celestials = sector.features.celestials.as_ref().unwrap();
        let mut obstacles = vec![(sector.generator.local_position, SelectableEntity::Generator)];
        for celestial in &celestials.celestials {
            let kind = match celestial.kind {
                CelestialKindSaveData::Star => SelectableEntity::Star,
                _ => SelectableEntity::Celestial,
            };
            obstacles.push((celestial.local_position, kind));
        }
        let stations = universe.stations.iter().filter(|x| x.colony.is_none());
        for station in stations {
            obstacles.push((station.position.local_position, SelectableEntity::Station));
        }

        let belt = celestials.asteroid_belt.as_ref().unwrap();
        for (i, (position, kind)) in obstacles.iter().enumerate() {
            assert!(!belt.area.is_too_close_to(*position));
            assert!(position.length() <= SIZE.max_orbit_radius());
            for (other, other_kind) in &obstacles[i + 1..] {
                // Everything on the same orbit has the same speed, all others are going to pass each other
                let orbits = (position.length() - other.length()).abs();
                let distance = if orbits < 0.01 {
                    position.distance(*other)
                } else {
                    orbits
                };
                let radius = kind.radius().max(other_kind.radius());
                assert!(
                    distance >= MINIMUM_DISTANCE_BETWEEN_STATIONS + radius,
                    "{position} is too close to {other}"
                );
            }
        }
    }

    #[test]
    fn colonies_are_on_their_planets() {
        let (_, universe) = create_universe();
        let celestials = universe.sectors[0].features.celestials.as_ref().unwrap();
        let mut colonies = 0;
        for station in &universe.stations {
            let Some(colony) = &station.colony else {
                continue;
            };
            colonies += 1;
            let mut planets = celestials.celestials.iter();
            let planet = planets.find(|x| x.id == colony.planet).unwrap();
            assert_eq!(planet.local_position, station.position.local_position);
            assert_eq!(planet.name, station.name);
        }
        assert_eq!(2, colonies);
    }
}
