//! Everything about loading images. Broken ones should be noticed when the game starts, and not when somebody looks at them.

use bevy::asset::{AssetApp, AssetPlugin, Assets};
use bevy::image::Image;
use bevy::prelude::{App, TaskPoolPlugin};
use game_data::GameData;
use graphics::{BrokenImages, SpriteHandles};
use std::path::{Path, PathBuf};
use std::time::Instant;

const ASSET_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

fn copy_directory(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_directory(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Creates a copy of our assets, which can then be modified.
fn copy_assets(test_name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    if directory.exists() {
        std::fs::remove_dir_all(&directory).unwrap();
    }
    copy_directory(Path::new(ASSET_DIRECTORY), &directory);
    directory
}

fn replace(file: PathBuf, from: &str, to: &str) {
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(content.contains(from));
    std::fs::write(file, content.replace(from, to)).unwrap();
}

fn load(asset_directory: &Path) -> Result<App, BrokenImages> {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: asset_directory.to_string_lossy().into(),
            ..Default::default()
        },
    ))
    .init_asset::<Image>();
    GameData::load(&asset_directory.join("data"), app.world_mut()).unwrap();
    SpriteHandles::load(asset_directory, &mut app)?;
    Ok(app)
}

#[test]
fn all_images_are_valid() {
    let app = load(Path::new(ASSET_DIRECTORY)).unwrap();
    assert!(app.world().contains_resource::<SpriteHandles>());
}

/// Otherwise their borders would look too bright.
#[test]
fn colors_of_task_icons_are_premultiplied() {
    let mut app = load(Path::new(ASSET_DIRECTORY)).unwrap();
    let sprites = app.world().resource::<SpriteHandles>();
    let images = [sprites.tasks.buy.clone(), sprites.construction_site.clone()];

    let start = Instant::now();
    let [is_premultiplied, unknown_is_premultiplied] = images.map(|image| {
        loop {
            app.update();
            if let Some(image) = app.world().resource::<Assets<Image>>().get(&image) {
                let pixels = image.data.as_ref().unwrap().as_chunks::<4>().0;
                break pixels.iter().all(|[r, g, b, a]| r.max(g).max(b) <= a);
            }
            assert!(start.elapsed().as_secs() < 60);
        }
    });
    assert!(is_premultiplied);
    assert!(!unknown_is_premultiplied);
}

#[test]
fn all_broken_images_are_listed_at_once() {
    let assets = copy_assets("all_broken_images_are_listed_at_once");
    let data = assets.join("data");
    let sprites = assets.join("sprites");

    // Typos in two different files, for the same image
    for (hull, sprite) in [("miner", "ship_miner"), ("transport", "ship_civilian")] {
        let file = data.join(format!("ship_hulls/ship_hull_{hull}.ron"));
        replace(file, sprite, "ship_civlian");
    }
    replace(data.join("items/silica_item.ron"), "silica.svg", "sand.svg");
    // Something that's used by both a data file and the game itself
    replace(
        data.join("asteroids/iron_asteroid.ron"),
        "asteroids/iron_asteroid.svg",
        "items/unknown.svg",
    );
    std::fs::remove_file(sprites.join("items/unknown.svg")).unwrap();
    std::fs::remove_file(sprites.join("gate.svg")).unwrap();
    std::fs::remove_file(sprites.join("task_icons/buy.svg")).unwrap();
    std::fs::write(sprites.join("star.svg"), "This isn't an image").unwrap();
    replace(sprites.join("planet.svg"), "width=\"32\"", "width=\"3200\"");

    let error = load(&assets).err().unwrap().to_string();
    let missing = std::fs::read(assets.join("missing")).unwrap_err();
    let code = "crates/graphics/src/sprite_handles.rs";

    let mut lines = error.lines();
    let headline = lines.next().unwrap();
    assert!(headline.contains(assets.to_str().unwrap()), "{headline}");
    for (image, reason, used_by) in [
        ("gate", missing.to_string(), vec![code]),
        (
            "items/sand",
            missing.to_string(),
            vec!["data/items/silica_item.ron"],
        ),
        (
            "items/unknown",
            missing.to_string(),
            vec![code, "data/asteroids/iron_asteroid.ron"],
        ),
        (
            "planet",
            "It has a size of 3200x32".to_string(),
            vec![code, "data/generator_upgrades/orbital_lock.ron"],
        ),
        (
            "ships/ship_civlian",
            missing.to_string(),
            vec![
                "data/ship_hulls/ship_hull_miner.ron",
                "data/ship_hulls/ship_hull_transport.ron",
            ],
        ),
        ("star", String::new(), vec![code]),
        ("task_icons/buy", missing.to_string(), vec![code]),
    ] {
        let line = lines.next().unwrap();
        let expected = format!("- sprites/{image}.svg: {reason}");
        assert!(line.starts_with(&expected), "{line}");
        for used_by in used_by {
            assert_eq!(
                Some(format!("    used by {used_by}").as_str()),
                lines.next()
            );
        }
    }
    assert_eq!(None, lines.next());
}

#[test]
fn slots_outside_of_the_hull_are_rejected() {
    let assets = copy_assets("slots_outside_of_the_hull_are_rejected");
    let hull = "data/ship_hulls/ship_hull_miner.ron";
    replace(
        assets.join(hull),
        "position: (3.8, 5.2)",
        "position: (1, 3)",
    );

    let error = load(&assets).err().unwrap().to_string();
    let lines: Vec<_> = error.lines().skip(1).collect();
    let expected = [
        "- sprites/ships/ship_miner.svg: One of the slots is outside of this image".to_string(),
        format!("    used by {hull}"),
    ];
    assert_eq!(expected.as_slice(), lines);
}
