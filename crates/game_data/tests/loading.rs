use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::image::Image;
use game_data::{
    GameData, GameDataError, IRON_ORE_ITEM_ID, ItemManifest, REFINED_METALS_RECIPE_ID,
    RecipeManifest,
};
use std::path::{Path, PathBuf};

const DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

fn create_app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
    app.init_asset::<Image>();
    app
}

/// Creates a copy of the actual game data, with one file being modified.
fn load_modified(test_name: &str, file: &str, from: &str, to: &str) -> Result<(), GameDataError> {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    std::fs::create_dir_all(&directory).unwrap();
    for entry in std::fs::read_dir(DATA_DIRECTORY).unwrap() {
        let entry = entry.unwrap();
        let mut content = std::fs::read_to_string(entry.path()).unwrap();
        if entry.file_name() == file {
            assert!(content.contains(from));
            content = content.replace(from, to);
        }
        std::fs::write(directory.join(entry.file_name()), content).unwrap();
    }

    GameData::load(&directory, create_app().world_mut())
}

#[test]
fn game_data_is_valid() {
    let mut app = create_app();
    GameData::load(Path::new(DATA_DIRECTORY), app.world_mut()).unwrap();

    let items = app.world().resource::<ItemManifest>();
    assert_eq!(20, items[IRON_ORE_ITEM_ID].size);

    let recipes = app.world().resource::<RecipeManifest>();
    let recipe = recipes.get_by_ref(&REFINED_METALS_RECIPE_ID).unwrap();
    assert_eq!(IRON_ORE_ITEM_ID, recipe.input[0].item_id);
}

#[test]
fn unknown_references_are_rejected() {
    let error = load_modified(
        "unknown_references",
        "recipes.ron",
        "iron_ore_item",
        "irno_ore_item",
    )
    .unwrap_err();
    assert!(error.to_string().contains("5 ORE -> 13 RM"), "{error}");
}

#[test]
fn duplicate_ids_are_rejected() {
    let error = load_modified(
        "duplicate_ids",
        "items.ron",
        "\"silica_item\"",
        "\"wafer_item\"",
    )
    .unwrap_err();
    assert!(error.to_string().contains("wafer_item"), "{error}");
}

#[test]
fn syntax_errors_mention_the_file() {
    let error = load_modified("syntax_errors", "asteroids.ron", "amount_min:", "min:").unwrap_err();
    assert!(error.to_string().contains("asteroids.ron"), "{error}");
}

#[test]
fn missing_files_are_rejected() {
    let result = GameData::load(Path::new("does/not/exist"), create_app().world_mut());
    assert!(matches!(result, Err(GameDataError::UnableToRead(_, _))));
}

#[test]
fn useless_modules_are_rejected() {
    let error = load_modified(
        "useless_modules",
        "storage_modules.ron",
        "capacity: 25000",
        "capacity: 0",
    )
    .unwrap_err();
    assert!(error.to_string().contains("Storage"), "{error}");
}
