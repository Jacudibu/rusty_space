use crate::multiplayer_menu::MultiplayerMenu;
use crate::save_menu::SaveMenu;
use bevy::app::{App, Plugin};
use bevy::input::ButtonInput;
use bevy::prelude::{
    IntoScheduleConfigs, KeyCode, OnExit, Res, ResMut, Resource, Update, in_state, resource_changed,
};
use bevy_egui::egui::{Align2, Id, Modal, vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::ApplicationState;
use multiplayer::MultiplayerStatus;
use player_input::ContextMenu;

const TOGGLE_KEY: KeyCode = KeyCode::Escape;

/// For everything that isn't about the universe itself.
pub struct GameMenuPlugin;
impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            // Whoever loads or joins another universe wants to play
            .add_systems(OnExit(ApplicationState::InGame), close)
            .add_systems(
                Update,
                (
                    toggle,
                    open_if_there_is_a_problem.run_if(resource_changed::<MultiplayerStatus>),
                )
                    .chain()
                    .run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_game_menu
                    .run_if(in_state(ApplicationState::InGame))
                    .run_if(|menu: Res<GameMenu>| menu.is_open),
            );
    }
}

#[derive(Resource, Default)]
pub struct GameMenu {
    pub is_open: bool,
}

fn close(mut menu: ResMut<GameMenu>) {
    menu.is_open = false;
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    context_menu: Res<ContextMenu>,
    mut menu: ResMut<GameMenu>,
) {
    // The same key also closes the context menu, and that's enough for now
    if keys.just_pressed(TOGGLE_KEY) && context_menu.opened().is_none() {
        menu.is_open = !menu.is_open;
    }
}

/// Players should know why they are suddenly alone, and might want to try it again.
fn open_if_there_is_a_problem(status: Res<MultiplayerStatus>, mut menu: ResMut<GameMenu>) {
    if matches!(*status, MultiplayerStatus::Offline(Some(_))) {
        menu.is_open = true;
    }
}

fn draw_game_menu(
    mut egui: EguiContexts,
    mut menu: ResMut<GameMenu>,
    mut save_menu: SaveMenu,
    mut multiplayer_menu: MultiplayerMenu,
) -> BevyResult {
    let context = egui.ctx_mut()?;
    let height = context.content_rect().height();
    let id = Id::new(Some("Game Menu"));
    // The buttons would move away from the mouse whenever something changes if this was centered
    let area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, height / 5.0));
    let response = Modal::new(id).area(area).show(context, |ui| {
        ui.set_width(300.0);
        let has_continued = ui.button("Continue (Esc)").clicked();
        ui.separator();
        save_menu.draw(ui);
        ui.separator();
        multiplayer_menu.draw(ui);
        has_continued
    });
    if response.inner || response.backdrop_response.clicked() {
        menu.is_open = false;
    }
    Ok(())
}
