use crate::closed_gates::ClosedGateWindow;
use crate::fleets::FleetWindow;
use crate::game_menu::GameMenu;
use crate::ship_templates::ShipTemplateWindow;
use crate::supply_and_demand::SupplyAndDemandWindow;
use bevy::app::{App, Plugin};
use bevy::prelude::{IntoScheduleConfigs, NextState, Res, ResMut, State, in_state};
use bevy_egui::egui::{self, Align2, Button, Context, Id, Vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::{ApplicationState, SimulationState};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use player_input::ConstructionMode;

const NAME: &str = "Button Bar";

/// Buttons for what players would otherwise only find by pressing the right key.
pub struct ButtonBarPlugin;
impl Plugin for ButtonBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_button_bar.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// How much space the bar takes up at the bottom of the screen.
pub fn height(context: &Context) -> f32 {
    let area = context.memory(|x| x.area_rect(Id::new(NAME)));
    area.map_or(0.0, |x| x.height())
}

#[allow(clippy::too_many_arguments)]
fn draw_button_bar(
    mut egui: EguiContexts,
    construction_mode: Res<State<ConstructionMode>>,
    mut next_construction_mode: ResMut<NextState<ConstructionMode>>,
    mut ship_templates: ResMut<ShipTemplateWindow>,
    mut fleets: ResMut<FleetWindow>,
    mut supply_and_demand: ResMut<SupplyAndDemandWindow>,
    mut closed_gates: ResMut<ClosedGateWindow>,
    simulation_state: Res<State<SimulationState>>,
    mut game_menu: ResMut<GameMenu>,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    egui::Window::new(NAME)
        .id(Id::new(NAME))
        .anchor(Align2::CENTER_BOTTOM, Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                // The text always stays the same, so that nothing moves away from the mouse
                let mut is_clicked = |text, is_active| {
                    let button = Button::new(text).selected(is_active);
                    ui.add(button).clicked()
                };

                let station = ConstructionMode::On;
                let is_building = construction_mode.get() == &station;
                if is_clicked("Build Station (V)", is_building) {
                    next_construction_mode.set(construction_mode.toggled(station));
                }
                if is_clicked("Ship Templates (T)", ship_templates.is_open) {
                    ship_templates.is_open = !ship_templates.is_open;
                }
                if is_clicked("Fleets (G)", fleets.is_open) {
                    fleets.is_open = !fleets.is_open;
                }
                if is_clicked("Supply and Demand (E)", supply_and_demand.is_open) {
                    supply_and_demand.is_open = !supply_and_demand.is_open;
                }
                if is_clicked("Closed Gates (Q)", closed_gates.is_open) {
                    closed_gates.is_open = !closed_gates.is_open;
                }
                let is_paused = simulation_state.get() == &SimulationState::Paused;
                if is_clicked("Pause (Space)", is_paused) {
                    player_commands.send(PlayerCommand::SetPaused(!is_paused));
                }
                // Nobody is able to click on this while the menu is open
                if is_clicked("Menu (Esc)", game_menu.is_open) {
                    game_menu.is_open = true;
                }
            });
        });
    Ok(())
}
