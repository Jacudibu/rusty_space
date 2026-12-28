use crate::multiplayer_menu::MultiplayerMenu;
use bevy::app::{App, Plugin};
use bevy::asset::io::file::FileAssetReader;
use bevy::input::ButtonInput;
use bevy::prelude::{IntoScheduleConfigs, KeyCode, MessageWriter, Res, Resource, Update, in_state};
use bevy_egui::egui::{Align2, Button};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use common::constants::BevyResult;
use common::states::ApplicationState;
use multiplayer::MultiplayerStatus;
use save_games::{SaveFileCommand, SaveFileStatus};
use std::path::PathBuf;

const SAVE_KEY: KeyCode = KeyCode::F5;
const LOAD_KEY: KeyCode = KeyCode::F9;

/// Allows players to save and load through shortcuts and buttons.
pub struct SaveMenuPlugin;
impl Plugin for SaveMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<QuicksavePath>()
            .add_systems(
                Update,
                handle_shortcuts.run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_save_menu.run_if(in_state(ApplicationState::InGame)),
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

fn draw_save_menu(
    mut context: EguiContexts,
    path: Res<QuicksavePath>,
    status: Res<SaveFileStatus>,
    mut save_commands: MessageWriter<SaveFileCommand>,
    mut multiplayer: MultiplayerMenu,
) -> BevyResult {
    egui::Window::new("Save Menu")
        .anchor(Align2::RIGHT_TOP, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context.ctx_mut()?, |ui| {
            // Error messages would make this window quite wide otherwise
            ui.set_max_width(200.0);
            ui.horizontal(|ui| {
                let enabled = !status.is_busy();
                if ui.add_enabled(enabled, Button::new("Save (F5)")).clicked() {
                    save_commands.write(SaveFileCommand::Save(path.0.clone()));
                }
                // Everyone else would still be in the previous universe
                let enabled = enabled && !multiplayer.is_client();
                let load = ui.add_enabled(enabled, Button::new("Load (F9)"));
                if load.clicked() {
                    save_commands.write(SaveFileCommand::Load(path.0.clone()));
                }
            });

            let text = match &*status {
                SaveFileStatus::Idle => None,
                SaveFileStatus::Saving(_) => Some("Saving..."),
                SaveFileStatus::Loading(_) => Some("Loading..."),
                SaveFileStatus::Saved { .. } => Some("Saved!"),
                SaveFileStatus::Loaded => Some("Loaded!"),
                SaveFileStatus::Failed(message) => Some(message.as_str()),
            };
            if let Some(text) = text {
                ui.label(text);
            }

            ui.separator();
            multiplayer.draw(ui);
        });

    Ok(())
}
