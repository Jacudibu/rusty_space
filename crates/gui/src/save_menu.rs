use bevy::app::{App, Plugin};
use bevy::asset::io::file::FileAssetReader;
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::prelude::{IntoScheduleConfigs, KeyCode, MessageWriter, Res, Resource, Update, in_state};
use bevy_egui::egui::{Button, Ui};
use common::states::ApplicationState;
use multiplayer::MultiplayerStatus;
use save_games::{SaveFileCommand, SaveFileStatus};
use std::path::PathBuf;

const SAVE_KEY: KeyCode = KeyCode::F5;
const LOAD_KEY: KeyCode = KeyCode::F9;

/// Allows players to save and load through shortcuts, and through buttons in the game menu.
pub struct SaveMenuPlugin;
impl Plugin for SaveMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<QuicksavePath>().add_systems(
            Update,
            handle_shortcuts.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// There's only a single save file for now, which will be replaced every time.
#[derive(Resource)]
pub struct QuicksavePath(pub PathBuf);

impl Default for QuicksavePath {
    fn default() -> Self {
        Self(FileAssetReader::get_base_path().join("saves/quicksave.ron"))
    }
}

fn handle_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    path: Res<QuicksavePath>,
    multiplayer: Res<MultiplayerStatus>,
    mut save_commands: MessageWriter<SaveFileCommand>,
) {
    if keys.just_pressed(SAVE_KEY) {
        save_commands.write(SaveFileCommand::Save(path.0.clone()));
    } else if keys.just_pressed(LOAD_KEY) && !multiplayer.is_client() {
        save_commands.write(SaveFileCommand::Load(path.0.clone()));
    }
}

#[derive(SystemParam)]
pub struct SaveMenu<'w> {
    path: Res<'w, QuicksavePath>,
    status: Res<'w, SaveFileStatus>,
    multiplayer: Res<'w, MultiplayerStatus>,
    commands: MessageWriter<'w, SaveFileCommand>,
}

impl SaveMenu<'_> {
    pub fn status(&self) -> &SaveFileStatus {
        &self.status
    }

    pub fn is_busy(&self) -> bool {
        self.status.is_busy()
    }

    pub fn save(&mut self) {
        self.commands
            .write(SaveFileCommand::Save(self.path.0.clone()));
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let enabled = !self.status.is_busy();
            if ui.add_enabled(enabled, Button::new("Save (F5)")).clicked() {
                self.save();
            }
            // Everyone else would still be in the previous universe
            let enabled = enabled && !self.multiplayer.is_client();
            if ui.add_enabled(enabled, Button::new("Load (F9)")).clicked() {
                self.commands
                    .write(SaveFileCommand::Load(self.path.0.clone()));
            }
        });
        if let Some(text) = describe(&self.status) {
            ui.label(text);
        }
    }
}

pub fn describe(status: &SaveFileStatus) -> Option<&str> {
    match status {
        SaveFileStatus::Idle => None,
        SaveFileStatus::Saving(_) => Some("Saving..."),
        SaveFileStatus::Loading(_) => Some("Loading..."),
        SaveFileStatus::Saved { .. } => Some("Saved!"),
        SaveFileStatus::Loaded => Some("Loaded!"),
        SaveFileStatus::Failed(message) => Some(message),
    }
}
