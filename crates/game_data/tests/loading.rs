use bevy::prelude::{Color, World};
use game_data::{
    AsteroidManifest, GameData, GameDataError, IRON_ORE_ITEM_ID, ItemId, ItemManifest,
    REFINED_METALS_RECIPE_T0_ID, RecipeManifest, SILICA_ITEM_ID,
};
use rstest::rstest;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

/// Creates a copy of the actual game data, which can then be modified.
fn copy_game_data(test_name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    if directory.exists() {
        std::fs::remove_dir_all(&directory).unwrap();
    }

    std::fs::create_dir_all(&directory).unwrap();
    for folder in std::fs::read_dir(DATA_DIRECTORY).unwrap() {
        let folder = folder.unwrap();
        if !folder.file_type().unwrap().is_dir() {
            std::fs::copy(folder.path(), directory.join(folder.file_name())).unwrap();
            continue;
        }

        let target = directory.join(folder.file_name());
        std::fs::create_dir_all(&target).unwrap();
        for file in std::fs::read_dir(folder.path()).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), target.join(file.file_name())).unwrap();
        }
    }
    directory
}

fn load(directory: &Path) -> Result<World, GameDataError> {
    let mut world = World::new();
    GameData::load(directory, &mut world)?;
    Ok(world)
}

/// Loads a copy of the actual game data, with one file being modified.
fn load_modified(
    test_name: &str,
    file: &str,
    from: &str,
    to: &str,
) -> Result<World, GameDataError> {
    let directory = copy_game_data(test_name);
    let file = directory.join(file);
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(content.contains(from));
    std::fs::write(file, content.replace(from, to)).unwrap();

    load(&directory)
}

#[test]
fn game_data_is_valid() {
    let world = load(Path::new(DATA_DIRECTORY)).unwrap();

    let items = world.resource::<ItemManifest>();
    assert_eq!(20, items[IRON_ORE_ITEM_ID].size);

    let recipes = world.resource::<RecipeManifest>();
    let recipe = recipes.get(&REFINED_METALS_RECIPE_T0_ID).unwrap();
    assert_eq!(IRON_ORE_ITEM_ID, recipe.input[0].item_id);
}

/// Players need to be able to recognize them from far away, and all of their images are white.
#[test]
fn every_ore_has_its_own_color() {
    let world = load(Path::new(DATA_DIRECTORY)).unwrap();
    let items = world.resource::<ItemManifest>();
    let mut colors = HashSet::new();
    for (_, item) in items.iter().filter(|(_, x)| x.color != Color::WHITE) {
        assert!(
            colors.insert(item.color.to_srgba().to_hex()),
            "{}",
            item.name
        );
    }
    for (_, asteroid) in world.resource::<AsteroidManifest>().iter() {
        let ore = &items[asteroid.material];
        assert_ne!(Color::WHITE, ore.color, "{}", ore.name);
    }

    let iron = items[IRON_ORE_ITEM_ID].color;
    assert_eq!(Color::srgb_u8(230, 140, 90), iron);
}

/// Otherwise nobody would be able to tell them apart.
#[test]
fn every_item_has_its_own_name_and_icon() {
    let world = load(Path::new(DATA_DIRECTORY)).unwrap();
    let mut names = HashSet::new();
    let mut icons = HashSet::new();
    for (_, item) in world.resource::<ItemManifest>().iter() {
        assert!(names.insert(&item.name), "{}", item.name);
        assert!(icons.insert(&item.icon), "{}", item.name);
    }
}

#[test]
fn file_names_are_ids() {
    let directory = copy_game_data("file_names_are_ids");
    let items = directory.join("items");
    std::fs::copy(items.join("silica_item.ron"), items.join("sand_item.ron")).unwrap();
    std::fs::write(items.join("notes.txt"), "This isn't an item").unwrap();

    let world = load(&directory).unwrap();
    let items = world.resource::<ItemManifest>();
    assert_eq!("Silica", items[ItemId::from_name("sand_item")].name);
    assert_eq!("Silica", items[SILICA_ITEM_ID].name);
    assert!(items.get(&ItemId::from_name("notes")).is_none());
}

/// The invalid file needs to be mentioned, since nobody wants to search through all of them.
#[rstest]
#[case::unknown_item(
    "recipes/refined_metals_recipe_t0.ron",
    "iron_ore_item",
    "irno_ore_item"
)]
#[case::unknown_material_of_module(
    "production_modules/silica_production_module_t0.ron",
    "crystal_ore_item",
    "crystal_item"
)]
#[case::unknown_material_of_hull("ship_hulls/ship_hull_miner.ron", "wafer_item", "waffle_item")]
#[case::unknown_material_of_ship_module(
    "ship_modules/gas_collector.ron",
    "silica_item",
    "sand_item"
)]
#[case::overlapping_slots(
    "ship_hulls/ship_hull_frigate.ron",
    "position: (12, 6)",
    "position: (12, 10)"
)]
#[case::useless_arc("ship_hulls/ship_hull_frigate.ron", "arc: 40", "arc: 0")]
#[case::missing_value_of_gun("ship_modules/beam.ron", "range: 500,", "")]
#[case::pointless_value("ship_modules/beam.ron", "damage: 20,", "damage: 10, capacity: 5,")]
#[case::useless_module("ship_modules/ore_bay.ron", "capacity: 120", "capacity: 0")]
#[case::asteroid_without_ore("asteroids/iron_asteroid.ron", "iron_ore_item", "hydrogen_item")]
#[case::ore_and_gas("items/ice_item.ron", "is_ore: true", "is_ore: true, is_gas: true")]
#[case::unknown_recipe(
    "production_modules/silica_production_module_t0.ron",
    "silica_recipe_t0",
    "sliica_recipe_t0"
)]
#[case::unknown_utilities("shipyard_modules/shipyard_module_t0.ron", "tool_item", "toll_item")]
#[case::unknown_material_of_asteroid(
    "asteroids/iron_asteroid.ron",
    "iron_ore_item",
    "irno_ore_item"
)]
#[case::useless_spaceport(
    "planet_buildings/spaceport.ron",
    "ship_capacity: 20",
    "ship_capacity: 0"
)]
#[case::unknown_ore("planet_climates/hot_climate.ron", "lithium_item", "litihum_item")]
#[case::unknown_additional_material(
    "planet_climates/cold_climate.ron",
    "composite_item",
    "compsite_item"
)]
#[case::no_mining(
    "planet_climates/cold_climate.ron",
    "mining_speed: 100",
    "mining_speed: 0"
)]
#[case::mining_speed_of_missing_ore(
    "planet_climates/molten_climate.ron",
    "(ore: \"lithium_item\"",
    "(ore: \"ice_item\""
)]
#[case::unknown_climate("planet_buildings/pump.ron", "temperate_climate", "temperat_climate")]
#[case::unknown_recipe_of_building("planet_buildings/pump.ron", "water_recipe", "watr_recipe")]
#[case::wrong_recipe_of_mine(
    "planet_buildings/iron_ore_mine.ron",
    "iron_ore_recipe_mine",
    "copper_ore_recipe_mine"
)]
#[case::missing_utilities("planet_buildings/pump.ron", "utilities: \"tool_item\",", "")]
#[case::no_space_in_building("planet_buildings/storage.ron", "capacity: 50000", "capacity: 0")]
#[case::missing_field("asteroids/iron_asteroid.ron", "amount:", "amuont:")]
#[case::misspelled_frequency("asteroids/cobalt_asteroid.ron", "frequency", "frequenzy")]
#[case::misspelled_optional_field("ship_modules/ore_mining_laser.ron", "strength", "strenght")]
#[case::invalid_color("items/iron_ore_item.ron", "#e68c5a", "orange")]
#[case::misspelled_color("items/iron_ore_item.ron", "color:", "colour:")]
#[case::no_storage_space(
    "storage_modules/storage_module_t0.ron",
    "capacity: 25000",
    "capacity: 0"
)]
#[case::unknown_tier("storage_modules/storage_module_t0.ron", "T0", "T9")]
#[case::no_build_speed(
    "shipyard_modules/shipyard_module_t0.ron",
    "build_speed: 100",
    "build_speed: 0"
)]
#[case::unknown_weapon("defense_modules/beam_defense_module_t1.ron", "\"beam\"", "\"bean\"")]
#[case::weapon_that_is_none(
    "defense_modules/beam_defense_module_t1.ron",
    "\"beam\"",
    "\"cargo_bay\""
)]
#[case::missing_size(
    "defense_modules/beam_defense_module_t2.ron",
    "\"beam\"",
    "\"pea_shooter\""
)]
#[case::no_turrets(
    "planet_buildings/beam_defense.ron",
    "small: 6, medium: 4, large: 1",
    ""
)]
#[case::useless_recycling("recycling_modules/recycling_module_t1.ron", "items: 20,", "items: 0,")]
#[case::strength_of_tractor_beam(
    "ship_modules/tractor_beam.ron",
    "weight: 3,",
    "weight: 3, strength: 5,"
)]
#[case::same_name_twice("cluster_names.ron", "\"Vega\"", "\"Rigel\"")]
fn mistakes_are_rejected(#[case] file: &str, #[case] from: &str, #[case] to: &str) {
    // Tests run at the same time, so each of them needs a directory of its own
    let test_name = format!("{file}_{from}_{to}").replace(|x: char| !x.is_alphanumeric(), "_");
    let error = load_modified(&test_name, file, from, to).unwrap_err();
    let file_name = file.rsplit('/').next().unwrap();
    assert!(error.to_string().contains(file_name), "{error}");
}

/// The game relies on these: Planets of every climate exist, and all colonies start with a spaceport.
#[rstest]
#[case("planet_climates", "cold_climate.ron")]
#[case("planet_buildings", "spaceport.ron")]
fn missing_files_are_rejected(#[case] folder: &str, #[case] file: &str) {
    let directory = copy_game_data(&format!("missing_{file}"));
    std::fs::remove_file(directory.join(folder).join(file)).unwrap();

    let error = load(&directory).unwrap_err();
    assert!(error.to_string().contains(folder), "{error}");
}

#[test]
fn missing_folders_are_rejected() {
    let directory = copy_game_data("missing_folders");
    std::fs::remove_dir_all(directory.join("recipes")).unwrap();

    let error = load(&directory).unwrap_err();
    assert!(matches!(&error, GameDataError::UnableToRead(path, _) if path.ends_with("recipes")));
}
