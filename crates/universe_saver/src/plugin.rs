use crate::snapshot::create_snapshot;
use bevy::app::{App, AppExit, Last, Plugin};
use bevy::log::{error, info};
use bevy::prelude::{
    IntoScheduleConfigs, Message, MessageReader, Messages, ResMut, Resource, World, in_state,
    on_message,
};
use bevy::tasks::{IoTaskPool, Task, block_on, futures::check_ready};
use common::states::ApplicationState;
use persistence::data::UniverseSaveData;
use persistence::save_file;
use persistence::save_file::SaveFileError;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use universe_loader::load_universe;

/// Saves and loads universes in the background.
pub struct UniverseSaverPlugin;
impl Plugin for UniverseSaverPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SaveFileCommand>();
        app.init_resource::<SaveFileStatus>();
        app.add_systems(
            Last,
            (
                // Everything that happened during this frame has already been applied, and the next tick hasn't started yet.
                (finish_active_task, execute_commands)
                    .chain()
                    .run_if(in_state(ApplicationState::InGame)),
                wait_for_unfinished_saves.run_if(on_message::<AppExit>),
            )
                .chain(),
        );
    }
}

/// Commands are ignored for as long as another one is still being processed.
#[derive(Message, Clone, Debug)]
pub enum SaveFileCommand {
    /// Creates or replaces the file at the given path.
    Save(PathBuf),
    /// Replaces the current universe with the one inside the given file.
    Load(PathBuf),
}

/// What we are working on, or the result of the most recent [SaveFileCommand].
#[derive(Resource, Default)]
pub enum SaveFileStatus {
    #[default]
    Idle,
    Saving(ActiveTask<()>),
    Loading(ActiveTask<Box<UniverseSaveData>>),
    Saved {
        duration: Duration,
    },
    Loaded,
    Failed(String),
}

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
            SaveFileCommand::Save(path) => {
                let snapshot = create_snapshot(world);
                SaveFileStatus::Saving(ActiveTask::spawn(move || {
                    save_file::write(&path, &snapshot)
                }))
            }
            SaveFileCommand::Load(path) => SaveFileStatus::Loading(ActiveTask::spawn(move || {
                save_file::read(&path).map(Box::new)
            })),
        };
        *world.resource_mut::<SaveFileStatus>() = status;
    }
}

fn finish_active_task(world: &mut World) {
    let mut status = world.resource_mut::<SaveFileStatus>();
    let new_status = match &mut *status {
        SaveFileStatus::Saving(active) => {
            let Some(result) = check_ready(&mut active.task) else {
                return;
            };
            match result {
                Ok(()) => {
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
                    load_universe(world, *data);
                    SaveFileStatus::Loaded
                }
                Err(error) => SaveFileStatus::failed("Loading", error),
            }
        }
        _ => return,
    };
    *world.resource_mut::<SaveFileStatus>() = new_status;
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
            Ok(()) => SaveFileStatus::Saved {
                duration: active.started_at.elapsed(),
            },
            Err(error) => SaveFileStatus::failed("Saving", error),
        };
    }
}
