use bevy::app::{App, Plugin};
use bevy::prelude::{IntoScheduleConfigs, NextState, Res, ResMut, State, in_state};
use bevy_egui::egui::{self, Align2, Button, Vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::ApplicationState;
use player_input::ConstructionMode;

/// Everything that's only there to try something out. Nothing in here needs a key.
pub struct DevToolsPlugin;
impl Plugin for DevToolsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_dev_tools.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

fn draw_dev_tools(
    mut egui: EguiContexts,
    construction_mode: Res<State<ConstructionMode>>,
    mut next_construction_mode: ResMut<NextState<ConstructionMode>>,
) -> BevyResult {
    egui::Window::new("Dev Tools")
        .anchor(Align2::RIGHT_TOP, Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            ui.menu_button("Dev tools", |ui| {
                let evil_gate = ConstructionMode::EvilGate;
                let is_active = construction_mode.get() == &evil_gate;
                let button = Button::new("Place Evil Gate").selected(is_active);
                let button = ui.add(button).on_hover_text(
                    "Enemies come out of it. It only works in sectors that don't belong to anybody.",
                );
                if button.clicked() {
                    next_construction_mode.set(construction_mode.toggled(evil_gate));
                }
            });
        });
    Ok(())
}
