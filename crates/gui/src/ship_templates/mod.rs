//! The window in which players design their ships.

mod editor;
mod list;
mod preview;

pub use preview::ShipTemplates;

use crate::icons::UiIcons;
use crate::scroll_area::create_scroll_area;
use crate::ship_templates::editor::Draft;
use crate::ship_templates::preview::{EditableShipTemplates, Preview};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    ButtonInput, Commands, IntoScheduleConfigs, KeyCode, OnExit, Res, ResMut, Resource, in_state,
};
use bevy_egui::egui::{self, Align2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::ApplicationState;
use game_data::GameData;
use ship_ai::AvailableDefaultRoles;

const TOGGLE_KEY: KeyCode = KeyCode::KeyT;

/// Allows players to design their own ships.
pub struct ShipTemplatePlugin;
impl Plugin for ShipTemplatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Preview>()
            .init_resource::<ShipTemplateWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            .add_systems(
                Update,
                toggle_window.run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_window.run_if(in_state(ApplicationState::InGame)),
            );
    }
}

#[derive(Resource, Default)]
pub struct ShipTemplateWindow {
    pub is_open: bool,
    /// What the player is working on. It's still there when the window is opened again.
    draft: Option<Draft>,
}

/// Knows everything about ships that don't exist yet.
#[derive(SystemParam)]
struct DesignContext<'w, 's> {
    game_data: GameData<'w>,
    available_roles: AvailableDefaultRoles<'w, 's>,
    icons: Res<'w, UiIcons>,
}

/// Other universes have other templates.
fn reset(mut commands: Commands) {
    commands.insert_resource(Preview::default());
    commands.insert_resource(ShipTemplateWindow::default());
}

fn toggle_window(keys: Res<ButtonInput<KeyCode>>, mut window: ResMut<ShipTemplateWindow>) {
    if keys.just_pressed(TOGGLE_KEY) {
        window.is_open = !window.is_open;
    }
}

fn draw_window(
    mut egui: EguiContexts,
    mut window: ResMut<ShipTemplateWindow>,
    mut templates: EditableShipTemplates,
    context: DesignContext,
) -> BevyResult {
    if !window.is_open {
        return Ok(());
    }

    let height = egui.ctx_mut()?.content_rect().height();
    egui::Window::new("Ship Templates")
        // Everything would keep on moving while players change their design if this was centered
        .anchor(Align2::CENTER_TOP, egui::vec2(0.0, height / 5.0))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            create_scroll_area(ui).show(ui, |ui| {
                if window.draft.is_some() {
                    editor::draw_draft(ui, &context, &mut window, &mut templates);
                } else {
                    list::draw_templates(ui, &context, &mut window, &mut templates);
                }
            });
        });
    Ok(())
}
