use crate::{
    FRAME_RATE, VisibleBubbles, click, create_app, is_in_menu, is_visible, press_escape, press_key,
    take_sent, visible_text,
};
use bevy::input::keyboard::Key;
use bevy::prelude::{App, AppExit, KeyCode};
use gui::QuicksavePath;
use rstest::rstest;
use save_games::{SaveFileCommand, SaveFileStatus};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use test_utils::helpers::{leave_universe, run_ticks};

const NEW_GAME: &str = "New Game";
const CONTINUE: &str = "Continue";
const JOIN: &str = "Join Multiplayer Game";
const EXIT: &str = "Exit Game";

/// Part of the window for building new stations.
const STATION_PLANNER: &str = "New Station";

#[test]
fn there_is_a_button_for_everything() {
    let mut app = create_app();
    leave_universe(&mut app);
    let expected = [FRAME_RATE, "Rusty Space", NEW_GAME, CONTINUE, JOIN, EXIT];
    let text = visible_text(&app);
    let is_performance = |x: &&str| x.starts_with("FPS") || x.starts_with("Sim");
    let text: Vec<_> = text.into_iter().filter(|x| !is_performance(x)).collect();
    assert_eq!(expected[1..], *text);
    // Same as the loading screen
    assert!(!app.world().resource::<VisibleBubbles>().0.is_empty());

    click(&mut app, EXIT);
    assert_eq!([AppExit::Success], *take_sent::<AppExit>(&mut app));
}

/// Nothing of the game is allowed to be visible in here, no matter what the player was up to before that.
#[test]
fn shortcuts_of_the_game_do_not_work() {
    let mut app = create_app();
    press_key(&mut app, KeyCode::KeyV, Key::Character("v".into()));
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, STATION_PLANNER));
    leave_universe(&mut app);

    let text = |app: &App| -> Vec<_> {
        let text = visible_text(app).into_iter();
        text.filter(|x| !x.starts_with("FPS"))
            .map(String::from)
            .collect()
    };
    let expected = text(&app);
    assert!(!is_visible(&app, STATION_PLANNER));
    let characters = [(KeyCode::KeyV, "v"), (KeyCode::Space, " ")];
    let keys = characters.map(|(code, key)| (code, Key::Character(key.into())));
    let keys = keys.into_iter().chain([
        (KeyCode::F5, Key::F5),
        (KeyCode::F9, Key::F9),
        (KeyCode::Escape, Key::Escape),
    ]);
    for (code, key) in keys {
        press_key(&mut app, code, key);
        run_ticks(&mut app, 5);
        assert_eq!(expected, text(&app), "{code:?}");
    }
    assert!(take_sent::<SaveFileCommand>(&mut app).is_empty());
}

#[rstest]
#[case::new_game(NEW_GAME, "Seed")]
#[case::join(JOIN, "IP address")]
fn it_is_possible_to_go_back(#[case] button: &str, #[case] content: &str) {
    let mut app = create_app();
    leave_universe(&mut app);
    for go_back in [press_escape, |app: &mut App| click(app, "Back (Esc)")] {
        click(&mut app, button);
        assert!(is_visible(&app, content));
        assert!(!is_visible(&app, EXIT));
        go_back(&mut app);
        assert!(!is_visible(&app, content));
        assert!(is_visible(&app, EXIT));
    }
}

/// Every test has its own directory, as they are executed at the same time.
fn set_quicksave_path(app: &mut App, test: &str) -> PathBuf {
    let directory = format!("rusty_space_{test}_{}", std::process::id());
    let path = std::env::temp_dir().join(directory).join("quicksave.ron");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    app.insert_resource(QuicksavePath(path.clone()));
    path
}

#[test]
fn the_latest_save_is_used_to_continue() {
    let mut app = create_app();
    let quicksave = set_quicksave_path(&mut app, "continue");
    leave_universe(&mut app);
    click(&mut app, CONTINUE);
    assert!(take_sent::<SaveFileCommand>(&mut app).is_empty());

    // It's not necessarily the one from the last time somebody has pressed F5
    let newer = quicksave.with_file_name("another_one.ron");
    for (path, age) in [(&quicksave, 20), (&newer, 10)] {
        let file = fs::File::create(path).unwrap();
        let time = SystemTime::now() - Duration::from_secs(age);
        file.set_modified(time).unwrap();
    }
    let mut app = create_app();
    app.insert_resource(QuicksavePath(quicksave.clone()));
    leave_universe(&mut app);
    click(&mut app, CONTINUE);
    let commands = take_sent::<SaveFileCommand>(&mut app);
    let [SaveFileCommand::Load(path)] = &*commands else {
        panic!("Unexpected commands: {commands:?}");
    };
    assert_eq!(&newer, path);

    // They're empty, so there's nothing to load
    while app.world().resource::<SaveFileStatus>().is_busy() {
        app.update();
    }
    run_ticks(&mut app, 5);
    assert!(is_in_menu(&app));
    assert!(is_visible(&app, "Loading failed"));
    fs::remove_dir_all(quicksave.parent().unwrap()).unwrap();
}

#[test]
fn problems_of_the_last_game_do_not_matter_anymore() {
    let mut app = create_app();
    app.insert_resource(SaveFileStatus::Failed("Saving failed".into()));
    run_ticks(&mut app, 5);
    assert!(is_visible(&app, "Saving failed"));
    leave_universe(&mut app);
    assert!(!is_visible(&app, "Saving failed"));
}
