use crate::loading::load_universe;
use crate::snapshot::create_snapshot;
use bevy::app::{App, AppExit, Last, Plugin};
use bevy::log::{error, info};
use bevy::prelude::{
    IntoScheduleConfigs, Message, MessageReader, Messages, ResMut, Resource, State, World,
    on_message,
};
use bevy::tasks::{IoTaskPool, Task, block_on, futures::check_ready};
use common::states::ApplicationState;
use persistence::data::UniverseSaveData;
use persistence::save_file;
use persistence::save_file::SaveFileError;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Reads and writes files in the background.
pub(crate) struct SaveFilePlugin;
impl Plugin for SaveFilePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SaveFileCommand>();
        app.init_resource::<SaveFileStatus>();
        app.init_resource::<SavedUntil>();
        app.add_systems(
            Last,
            (
                // Everything that happened during this frame has already been applied, and the next tick hasn't started yet.
                (finish_active_task, execute_commands)
                    .chain()
                    .run_if(ApplicationState::is_not_loading),
                wait_for_unfinished_saves.run_if(on_message::<AppExit>),
            )
                .chain(),
        );
    }
}

/// Commands are ignored for as long as another one is still being processed.
#[derive(Message, Clone, Debug)]
pub enum SaveFileCommand {
    /// Creates or replaces the file at the given path. Ignored if there isn't any universe.
    Save(PathBuf),
    /// Replaces the current universe with the one inside the given file.
    Load(PathBuf),
}

/// What we are working on, or the result of the most recent [SaveFileCommand].
#[derive(Resource, Default)]
pub enum SaveFileStatus {
    #[default]
    Idle,
    /// Results in the time inside the universe that's been saved.
    Saving(ActiveTask<Duration>),
    Loading(ActiveTask<Box<UniverseSaveData>>),
    Saved {
        duration: Duration,
    },
    Loaded,
    Failed(String),
}

/// The [SimulationTime] up to which nothing gets lost if somebody leaves the current universe.
/// None if it hasn't been saved so far.
#[derive(Resource, Copy, Clone, Debug, Default, PartialEq)]
pub struct SavedUntil(pub Option<Duration>);

pub struct ActiveTask<T> {
    started_at: Instant,
    task: Task<Result<T, SaveFileError>>,
}

impl<T: Send + 'static> ActiveTask<T> {
    fn spawn(work: impl FnOnce() -> Result<T, SaveFileError> + Send + 'static) -> Self {
        Self {
            started_at: Instant::now(),
            task: IoTaskPool::get().spawn(async move { work() }),
        }
    }
}

impl SaveFileStatus {
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Saving(_) | Self::Loading(_))
    }

    fn failed(action: &str, error: SaveFileError) -> Self {
        error!("{action} failed: {error}");
        Self::Failed(format!("{action} failed: {error}"))
    }
}

fn execute_commands(world: &mut World) {
    let commands: Vec<_> = world
        .resource_mut::<Messages<SaveFileCommand>>()
        .drain()
        .collect();

    for command in commands {
        if world.resource::<SaveFileStatus>().is_busy() {
            info!("Ignoring {command:?}, there's another one that's still being processed.");
            continue;
        }

        let status = match command {
            SaveFileCommand::Save(_) if !is_in_game(world) => continue,
            SaveFileCommand::Save(path) => {
                let snapshot = create_snapshot(world);
                SaveFileStatus::Saving(ActiveTask::spawn(move || {
                    save_file::write(&path, &snapshot)?;
                    Ok(snapshot.session.simulation_time)
                }))
            }
            SaveFileCommand::Load(path) => SaveFileStatus::Loading(ActiveTask::spawn(move || {
                save_file::read(&path).map(Box::new)
            })),
        };
        *world.resource_mut::<SaveFileStatus>() = status;
    }
}

fn is_in_game(world: &World) -> bool {
    let state = world.resource::<State<ApplicationState>>();
    state.get() == &ApplicationState::InGame
}

/// Returns the save file that has been written most recently, or None if there isn't any.
pub fn find_latest_save(directory: &Path) -> Option<PathBuf> {
    // It's fine if the directory doesn't exist, that's the case until somebody saves for the first time
    let files = fs::read_dir(directory).ok()?.flatten();
    let saves = files.filter(|x| {
        let path = x.path();
        path.extension().is_some_and(|x| x == "ron") && path.is_file()
    });
    let saves = saves.filter_map(|x| Some((x.metadata().ok()?.modified().ok()?, x.path())));
    saves.max().map(|(_, path)| path)
}

fn finish_active_task(world: &mut World) {
    let mut status = world.resource_mut::<SaveFileStatus>();
    let mut saved_until = None;
    let new_status = match &mut *status {
        SaveFileStatus::Saving(active) => {
            let Some(result) = check_ready(&mut active.task) else {
                return;
            };
            match result {
                Ok(time) => {
                    saved_until = Some(time);
                    let duration = active.started_at.elapsed();
                    info!("Saved within {duration:.1?}");
                    SaveFileStatus::Saved { duration }
                }
                Err(error) => SaveFileStatus::failed("Saving", error),
            }
        }
        SaveFileStatus::Loading(active) => {
            let Some(result) = check_ready(&mut active.task) else {
                return;
            };
            match result {
                Ok(data) => {
                    info!("Read within {:.1?}", active.started_at.elapsed());
                    saved_until = Some(data.session.simulation_time);
                    load_universe(world, *data);
                    SaveFileStatus::Loaded
                }
                Err(error) => SaveFileStatus::failed("Loading", error),
            }
        }
        _ => return,
    };
    *world.resource_mut::<SaveFileStatus>() = new_status;
    if saved_until.is_some() {
        world.insert_resource(SavedUntil(saved_until));
    }
}

/// Closing the game right after saving shouldn't result in losing everything.
fn wait_for_unfinished_saves(
    mut exit_events: MessageReader<AppExit>,
    mut status: ResMut<SaveFileStatus>,
) {
    exit_events.clear();
    if let SaveFileStatus::Saving(active) = &mut *status {
        info!("Waiting for the game to be saved...");
        *status = match block_on(&mut active.task) {
            Ok(_) => SaveFileStatus::Saved {
                duration: active.started_at.elapsed(),
            },
            Err(error) => SaveFileStatus::failed("Saving", error),
        };
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn the_latest_save_is_the_one_that_was_written_last() {
        let directory = format!("rusty_space_latest_save_{}", std::process::id());
        let directory = std::env::temp_dir().join(directory);
        assert_eq!(None, find_latest_save(&directory));

        let create = |name: &str, age| {
            let path = directory.join(name);
            let file = fs::File::create(&path).unwrap();
            let time = SystemTime::now() - Duration::from_secs(age);
            file.set_modified(time).unwrap();
            path
        };
        fs::create_dir_all(directory.join("out_of_sync.ron")).unwrap();
        create("player_name.txt", 0);
        create("unfinished.tmp", 0);
        assert_eq!(None, find_latest_save(&directory));

        create("a.ron", 30);
        let latest = create("b.ron", 10);
        create("c.ron", 20);
        assert_eq!(Some(latest), find_latest_save(&directory));

        fs::remove_dir_all(directory).unwrap();
    }
}
