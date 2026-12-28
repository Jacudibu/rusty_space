use crate::build_order::{WARNING_COLOR, draw_build_order_editor, draw_expected_result};
use crate::scroll_area::create_scroll_area;
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, in_state};
use bevy_egui::egui::{Align2, Ui};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use common::components::StationExtensions;
use common::constants::BevyResult;
use common::states::ApplicationState;
use common::stock_planner::StockPlanner;
use common::types::queued_module::QueuedModule;
use game_data::{ConstructableModuleId, ConstructableModules, ItemManifest};
use player_input::{ConstructionMode, ConstructionSiteTarget, PlannedStation};

/// Provides a UI to choose the modules of new stations.
pub struct StationPlannerPlugin;
impl Plugin for StationPlannerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_station_planner
                .run_if(in_state(ConstructionMode::On))
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

fn draw_station_planner(
    mut context: EguiContexts,
    mut planned_station: ResMut<PlannedStation>,
    target: Option<Res<ConstructionSiteTarget>>,
    modules: ConstructableModules,
    stock_planner: StockPlanner,
) -> BevyResult {
    egui::Window::new("Station Planner")
        .anchor(Align2::RIGHT_CENTER, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context.ctx_mut()?, |ui| {
            create_scroll_area(ui).show(ui, |ui| {
                ui.heading("New Station");
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut planned_station.entered_name);
                });

                // Nobody knows yet where it's going to be, so there might be a star
                let is_available = |_: &ConstructableModuleId| true;
                let build_order = planned_station.build_order();
                if let Some(change) =
                    draw_build_order_editor(ui, &modules, is_available, build_order, 0)
                {
                    planned_station.change(change);
                }

                if planned_station.build_order().is_empty() {
                    ui.label("Add at least one module to place this station.");
                    return;
                }

                draw_required_materials(
                    ui,
                    &modules,
                    &stock_planner.items,
                    planned_station.build_order(),
                );
                let planned_modules = planned_station.build_order().iter().map(|x| x.module);
                draw_expected_result(
                    ui,
                    &stock_planner.items,
                    &modules,
                    &stock_planner.create_plan(None, None, None, planned_modules),
                    &StationExtensions::default(),
                    planned_station.build_order(),
                );
                ui.separator();
                match target.as_ref().and_then(|x| x.problem()) {
                    Some(problem) if target.as_ref().is_some_and(|x| x.sector_pos.is_some()) => {
                        ui.colored_label(WARNING_COLOR, problem.to_string())
                    }
                    _ => ui.label("Click on the map to place it, press V to cancel."),
                };
            });
        });

    Ok(())
}

fn draw_required_materials(
    ui: &mut Ui,
    modules: &ConstructableModules,
    items: &ItemManifest,
    build_order: &[QueuedModule],
) {
    ui.strong("Required Materials");
    for (item, amount) in modules.required_materials(build_order.iter().map(|x| x.module)) {
        ui.label(format!("{amount} x {}", items[item].name));
    }
}
