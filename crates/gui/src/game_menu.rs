use crate::multiplayer_menu::MultiplayerMenu;
use crate::save_menu::SaveMenu;
use crate::selection::UpgradeWindow;
use crate::ship_templates::ShipTemplateWindow;
use crate::station_window::StationWindow;
use bevy::app::{App, AppExit, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::prelude::{
    IntoScheduleConfigs, KeyCode, MessageWriter, NextState, OnExit, Res, ResMut, Resource, Update,
    in_state, resource_changed,
};
use bevy_egui::egui::{Align2, Button, Id, Modal, Ui, vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::simulation_time::SimulationTime;
use common::states::ApplicationState;
use multiplayer::MultiplayerStatus;
use player_input::{BuildingPicker, ContextMenu, SelectionMenu};
use save_games::{SaveFileStatus, SavedUntil};
use std::time::Duration;

const TOGGLE_KEY: KeyCode = KeyCode::Escape;

/// Losing less than that isn't worth a question. Otherwise, there'd always be one, as the menu doesn't stop the game.
const NOT_WORTH_SAVING: Duration = Duration::from_secs(10);

/// For everything that isn't about the universe itself.
pub struct GameMenuPlugin;
impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameMenu>()
            // Whoever loads another universe wants to play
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
    /// Something has to happen first before the player is able to leave.
    exit: Option<PendingExit>,
}

#[derive(Copy, Clone)]
struct PendingExit {
    destination: Destination,
    /// Otherwise, we are still waiting for the player to decide about that.
    is_saving: bool,
}

#[derive(Copy, Clone)]
enum Destination {
    MainMenu,
    Desktop,
}

fn close(mut menu: ResMut<GameMenu>) {
    *menu = GameMenu::default();
}

#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    context_menu: Res<ContextMenu>,
    selection_menu: Res<SelectionMenu>,
    station_window: Res<StationWindow>,
    ship_templates: Res<ShipTemplateWindow>,
    building_picker: Res<BuildingPicker>,
    upgrade_window: Res<UpgradeWindow>,
    mut menu: ResMut<GameMenu>,
) {
    // The same key also closes these, and that's enough for now
    let is_anything_else_open = context_menu.opened().is_some()
        || selection_menu.opened().is_some()
        || station_window.is_icon_editor_open()
        || ship_templates.is_icon_editor_open()
        || building_picker.is_active()
        || upgrade_window.is_open();
    if keys.just_pressed(TOGGLE_KEY) && (menu.is_open || !is_anything_else_open) {
        *menu = GameMenu {
            is_open: !menu.is_open,
            exit: None,
        };
    }
}

/// Players should know why they are suddenly alone.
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
    mut exit_menu: ExitMenu,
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
        ui.separator();
        exit_menu.draw(ui, &mut menu.exit, &mut save_menu, &mut multiplayer_menu);
        has_continued
    });
    if response.inner || response.backdrop_response.clicked() {
        *menu = GameMenu::default();
    }
    Ok(())
}

/// The part of the menu for leaving the universe. Asks first if something would get lost.
#[derive(SystemParam)]
struct ExitMenu<'w> {
    saved_until: Res<'w, SavedUntil>,
    simulation_time: Res<'w, SimulationTime>,
    next_state: ResMut<'w, NextState<ApplicationState>>,
    app_exit: MessageWriter<'w, AppExit>,
}

impl ExitMenu<'_> {
    fn draw(
        &mut self,
        ui: &mut Ui,
        pending: &mut Option<PendingExit>,
        save_menu: &mut SaveMenu,
        multiplayer_menu: &mut MultiplayerMenu,
    ) {
        let Some(exit) = *pending else {
            for (text, destination) in [
                ("Exit to Main Menu", Destination::MainMenu),
                ("Exit Game", Destination::Desktop),
            ] {
                let button = ui.add_enabled(!save_menu.is_busy(), Button::new(text));
                if !button.clicked() {
                } else if multiplayer_menu.is_client() || !self.is_worth_saving() {
                    // The host still has everything that has happened in their universe
                    self.leave(destination, multiplayer_menu);
                } else {
                    *pending = Some(PendingExit {
                        destination,
                        is_saving: false,
                    });
                }
            }
            return;
        };

        if exit.is_saving {
            match save_menu.status() {
                SaveFileStatus::Saved { .. } => {
                    *pending = None;
                    self.leave(exit.destination, multiplayer_menu);
                }
                // The reason is visible in the part above this one, and staying here is the only way to not lose anything
                SaveFileStatus::Failed(_) => *pending = None,
                _ => {}
            }
            return;
        }

        ui.label(self.describe_last_save());
        let save = ui.button("Save and Exit");
        if ui.button("Exit without Saving").clicked() {
            self.leave(exit.destination, multiplayer_menu);
        } else if save.clicked() {
            save_menu.save();
            *pending = Some(PendingExit {
                is_saving: true,
                ..exit
            });
        } else if ui.button("Stay").clicked() {
            *pending = None;
        }
    }

    fn time_since_last_save(&self) -> Option<Duration> {
        let now = self.simulation_time.total();
        self.saved_until.0.map(|x| now.saturating_sub(x))
    }

    fn is_worth_saving(&self) -> bool {
        self.time_since_last_save()
            .is_none_or(|x| x >= NOT_WORTH_SAVING)
    }

    fn describe_last_save(&self) -> String {
        let Some(time) = self.time_since_last_save() else {
            return "You haven't saved this game yet.".into();
        };
        let (amount, unit) = match time.as_secs() {
            seconds @ 0..60 => (seconds, "second"),
            seconds => (seconds / 60, "minute"),
        };
        let plural = if amount == 1 { "" } else { "s" };
        format!("Your last save was {amount} {unit}{plural} ago.")
    }

    fn leave(&mut self, destination: Destination, multiplayer_menu: &mut MultiplayerMenu) {
        multiplayer_menu.leave();
        match destination {
            Destination::MainMenu => self.next_state.set(ApplicationState::Menu),
            Destination::Desktop => {
                self.app_exit.write(AppExit::Success);
            }
        }
    }
}
