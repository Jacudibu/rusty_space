//! Turns a running universe into save data, and back again.

mod loading;
mod save_files;
mod snapshot;
mod tasks;

pub use loading::{LoadingBudget, LoadingProgress, LoadingState, MinStepDuration, load_universe};
pub use save_files::{SaveFileCommand, SaveFileStatus, SavedUntil, find_latest_save};
pub use snapshot::create_snapshot;

use bevy::app::{App, Plugin};

/// Loads the universe whenever we enter [ApplicationState::LoadingUniverse](common::states::ApplicationState::LoadingUniverse),
/// and takes care of save files.
pub struct SaveGamesPlugin;

impl Plugin for SaveGamesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((loading::LoadingPlugin, save_files::SaveFilePlugin));
    }
}
