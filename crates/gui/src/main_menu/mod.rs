//! Everything players are able to do without a universe.

mod map_preview;
mod new_game;

use crate::background::{Background, draw_title};
use crate::multiplayer_menu::{MultiplayerMenu, WARNING_COLOR};
use crate::save_menu::QuicksavePath;
use bevy::app::{App, AppExit, Plugin};
use bevy::input::ButtonInput;
use bevy::prelude::{
    Commands, IntoScheduleConfigs, KeyCode, MessageWriter, NextState, OnEnter, Res, ResMut,
    Resource, Update, in_state, resource_changed,
};
use bevy_egui::egui::{
    Align2, Area, Button, Context, Frame, Id, Rect, Response, RichText, Ui, UiBuilder, Vec2, vec2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::{ApplicationState, MenuState};
use map_preview::MapPreview;
use multiplayer::MultiplayerStatus;
use new_game::{NewGameDraft, NewGameMenu};
use save_games::{SaveFileCommand, SaveFileStatus, find_latest_save};
use std::path::PathBuf;

const BACK_KEY: KeyCode = KeyCode::Escape;

/// The first thing players see, unless they've started the game with some arguments.
pub struct MainMenuPlugin;
impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NewGameDraft>()
            .init_resource::<MapPreview>()
            .init_resource::<LatestSave>()
            .add_systems(
                OnEnter(ApplicationState::Menu),
                (
                    look_for_latest_save,
                    forget_old_problems,
                    NewGameDraft::choose_another_seed,
                ),
            )
            .add_systems(
                Update,
                (
                    go_back,
                    show_multiplayer_status.run_if(resource_changed::<MultiplayerStatus>),
                )
                    .chain()
                    .run_if(in_state(ApplicationState::Menu)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (
                    draw_main_menu.run_if(in_state(MenuState::MainMenu)),
                    draw_new_game_menu.run_if(in_state(MenuState::NewGame)),
                    draw_join_menu.run_if(in_state(MenuState::JoinGame)),
                ),
            );
    }
}

/// None if nobody has ever saved anything.
#[derive(Resource, Default)]
struct LatestSave(Option<PathBuf>);

fn look_for_latest_save(quicksave: Res<QuicksavePath>, mut commands: Commands) {
    let directory = quicksave.0.parent();
    commands.insert_resource(LatestSave(directory.and_then(find_latest_save)));
}

/// Nobody cares about what went wrong in their last game.
fn forget_old_problems(mut status: ResMut<SaveFileStatus>) {
    if matches!(*status, SaveFileStatus::Failed(_)) {
        *status = SaveFileStatus::Idle;
    }
}

fn go_back(
    keys: Res<ButtonInput<KeyCode>>,
    mut next_page: ResMut<NextState<MenuState>>,
    mut multiplayer: MultiplayerMenu,
) {
    if keys.just_pressed(BACK_KEY) {
        multiplayer.leave_if_client();
        next_page.set_if_different(MenuState::MainMenu);
    }
}

/// It's also possible to join somebody with a command line argument.
fn show_multiplayer_status(
    status: Res<MultiplayerStatus>,
    mut next_page: ResMut<NextState<MenuState>>,
) {
    if *status != MultiplayerStatus::Offline(None) {
        next_page.set_if_different(MenuState::JoinGame);
    }
}

fn draw_main_menu(
    mut egui: EguiContexts,
    mut background: Background,
    latest_save: Res<LatestSave>,
    save_status: Res<SaveFileStatus>,
    mut save_commands: MessageWriter<SaveFileCommand>,
    mut next_page: ResMut<NextState<MenuState>>,
    mut app_exit: MessageWriter<AppExit>,
) -> BevyResult {
    let mut ui = background.draw(egui.ctx_mut()?);
    let content = Rect::from_center_size(ui.max_rect().center(), vec2(300.0, 320.0));
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        ui.vertical_centered(|ui| {
            draw_title(ui);
            ui.add_space(20.0);

            // It'd be confusing to end up in another universe while still choosing the next one
            let is_idle = !save_status.is_busy();
            if draw_button(ui, "New Game", is_idle).clicked() {
                next_page.set(MenuState::NewGame);
            }
            let continue_button = draw_button(ui, "Continue", is_idle && latest_save.0.is_some());
            if let Some(path) = &latest_save.0
                && continue_button.clicked()
            {
                save_commands.write(SaveFileCommand::Load(path.clone()));
            }
            if draw_button(ui, "Join Multiplayer Game", is_idle).clicked() {
                next_page.set(MenuState::JoinGame);
            }
            if draw_button(ui, "Exit Game", true).clicked() {
                app_exit.write(AppExit::Success);
            }

            match &*save_status {
                SaveFileStatus::Loading(_) => {
                    ui.label("Loading...");
                }
                SaveFileStatus::Failed(problem) => {
                    ui.colored_label(WARNING_COLOR, problem);
                }
                _ => {}
            }
        });
    });
    Ok(())
}

fn draw_new_game_menu(
    mut egui: EguiContexts,
    mut background: Background,
    mut menu: NewGameMenu,
    mut next_page: ResMut<NextState<MenuState>>,
) -> BevyResult {
    let context = egui.ctx_mut()?;
    background.draw(context);
    if draw_panel(context, "New Game", |ui, size| menu.draw(ui, size)) {
        next_page.set(MenuState::MainMenu);
    }
    Ok(())
}

fn draw_join_menu(
    mut egui: EguiContexts,
    mut background: Background,
    mut multiplayer: MultiplayerMenu,
    mut next_page: ResMut<NextState<MenuState>>,
) -> BevyResult {
    let context = egui.ctx_mut()?;
    background.draw(context);
    draw_panel(context, "Join Multiplayer Game", |ui, _| {
        ui.set_width(320.0);
        ui.heading("Join Multiplayer Game");
        ui.add_space(8.0);
        multiplayer.draw_join(ui);
        ui.add_space(8.0);
        if ui.button("Back (Esc)").clicked() {
            multiplayer.leave_if_client();
            next_page.set(MenuState::MainMenu);
        }
    });
    Ok(())
}

fn draw_button(ui: &mut Ui, text: &str, is_enabled: bool) -> Response {
    let button = Button::new(RichText::new(text).size(18.0)).min_size(vec2(260.0, 40.0));
    let response = ui.add_enabled(is_enabled, button);
    ui.add_space(8.0);
    response
}

/// Draws something in the center of the window, and tells it how much space there is. Nobody is able to move it around.
/// Text would be hard to read without anything between it and the background.
fn draw_panel<T>(
    context: &Context,
    name: &str,
    draw_content: impl FnOnce(&mut Ui, Vec2) -> T,
) -> T {
    const DISTANCE_TO_WINDOW_BORDER: f32 = 24.0;
    let frame = Frame::window(&context.global_style()).inner_margin(16.0);
    let size = context.content_rect().shrink(DISTANCE_TO_WINDOW_BORDER);
    let size = size.size() - frame.total_margin().sum();
    let area = Area::new(Id::new(name)).anchor(Align2::CENTER_CENTER, Vec2::ZERO);
    let response = area.show(context, |ui| {
        frame.show(ui, |ui| draw_content(ui, size)).inner
    });
    response.inner
}
