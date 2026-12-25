use crate::construction_site_placement::ConstructionMode;
use crate::gui::create_scroll_area;
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, in_state};
use bevy_egui::egui::{Align2, Color32, Ui};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use common::commands::BuildOrderChange;
use common::components::StationExtensions;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::constants::BevyResult;
use common::stock_planner::StockPlanner;
use economy::StockUsage;
use game_data::{
    ConstructableModuleId, ConstructableModules, DOCKING_MODULE_ID, ItemManifest,
    SILICA_PRODUCTION_MODULE_ID, STORAGE_MODULE_ID,
};
use std::ops::Not;

const WARNING_COLOR: Color32 = Color32::ORANGE;

/// Provides a UI to choose the modules of new stations.
pub struct StationPlannerPlugin;
impl Plugin for StationPlannerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlannedStation>().add_systems(
            EguiPrimaryContextPass,
            draw_station_planner.run_if(in_state(ConstructionMode::On)),
        );
    }
}

/// The station that's going to be placed next. Persists after placement, so it's easy to build the same thing multiple times.
#[derive(Resource)]
pub struct PlannedStation {
    name: String,
    pub build_order: Vec<ConstructableModuleId>,
}

impl Default for PlannedStation {
    fn default() -> Self {
        Self {
            name: Self::DEFAULT_NAME.into(),
            build_order: vec![
                ConstructableModuleId::StorageModule(STORAGE_MODULE_ID),
                ConstructableModuleId::DockingModule(DOCKING_MODULE_ID),
                ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_ID),
            ],
        }
    }
}

impl PlannedStation {
    const DEFAULT_NAME: &'static str = "Fancy Station";

    pub fn name(&self) -> &str {
        let name = self.name.trim();
        if name.is_empty() {
            Self::DEFAULT_NAME
        } else {
            name
        }
    }
}

fn draw_station_planner(
    mut context: EguiContexts,
    mut planned_station: ResMut<PlannedStation>,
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
                    ui.text_edit_singleline(&mut planned_station.name);
                });

                if let Some(change) =
                    draw_build_order_editor(ui, &modules, &planned_station.build_order, 0)
                {
                    change.apply(&mut planned_station.build_order, 0);
                }

                if planned_station.build_order.is_empty() {
                    ui.label("Add at least one module to place this station.");
                    return;
                }

                draw_required_materials(
                    ui,
                    &modules,
                    &stock_planner.items,
                    &planned_station.build_order,
                );
                draw_expected_result(
                    ui,
                    &stock_planner,
                    &modules,
                    None,
                    None,
                    &StationExtensions::default(),
                    &planned_station.build_order,
                );
                ui.separator();
                ui.label("Click on the map to place it, press V to cancel.");
            });
        });

    Ok(())
}

/// Lists all the modules which are going to be built, and those which could be added.
///
/// # Returns
/// The change requested by the user, if there is any.
#[must_use]
pub fn draw_build_order_editor(
    ui: &mut Ui,
    modules: &ConstructableModules,
    build_order: &[ConstructableModuleId],
    modules_in_progress: usize,
) -> Option<BuildOrderChange> {
    let mut result = None;

    ui.strong("Build Order");
    for (index, module) in build_order.iter().enumerate() {
        ui.push_id(("build_order", index), |ui| {
            ui.horizontal(|ui| {
                let is_in_progress = index < modules_in_progress;
                let can_be_moved = index > modules_in_progress;
                if ui
                    .add_enabled(can_be_moved, egui::Button::new("⬆").small())
                    .clicked()
                {
                    result = Some(BuildOrderChange::MoveForward(index));
                }
                if ui
                    .add_enabled(is_in_progress.not(), egui::Button::new("x").small())
                    .clicked()
                {
                    result = Some(BuildOrderChange::Remove(index));
                }
                ui.label(format!("{}. {}", index + 1, modules.name(module)));
            });
        });
    }

    ui.strong("Available Modules");
    for (id, name) in modules.all() {
        if ui.small_button(format!("+ {name}")).clicked() {
            result = Some(BuildOrderChange::Add(id));
        }
    }

    result
}

fn draw_required_materials(
    ui: &mut Ui,
    modules: &ConstructableModules,
    items: &ItemManifest,
    build_order: &[ConstructableModuleId],
) {
    ui.strong("Required Materials");
    for (item, amount) in modules.required_materials(build_order) {
        ui.label(format!("{amount} x {}", items[item].name));
    }
}

/// Describes what the station is going to be capable of once all planned modules have been built.
pub fn draw_expected_result(
    ui: &mut Ui,
    stock_planner: &StockPlanner,
    modules: &ConstructableModules,
    production: Option<&ProductionFacility>,
    shipyard: Option<&Shipyard>,
    extensions: &StationExtensions,
    build_order: &[ConstructableModuleId],
) {
    ui.strong("Once everything is built");

    let extensions = extensions.clone().with_modules(build_order);
    match extensions.storage_capacity(modules) {
        0 => ui.colored_label(
            WARNING_COLOR,
            "No storage, so it can't produce or trade anything",
        ),
        capacity => ui.label(format!("Storage: {capacity}")),
    };
    match extensions.docking_capacity(modules) {
        None => ui.colored_label(WARNING_COLOR, "No docking bay, so ships can't trade here"),
        Some(docking) => ui.label(format!(
            "Docking: {} ships, {} at once",
            docking.ships, docking.simultaneous_interactions
        )),
    };

    let plan = stock_planner.create_plan(production, shipyard, build_order);
    for (item, usage) in plan.items() {
        let description = match usage {
            StockUsage::Buy => "Buys",
            StockUsage::BuyMissing => "Buys additional",
            StockUsage::Sell => "Sells",
            StockUsage::SellSurplus => "Sells surplus",
            StockUsage::Internal => "Produces its own",
        };
        ui.label(format!("{description} {}", stock_planner.items[item].name));
    }
}

/// Whether there's a station which could be placed.
pub fn is_anything_planned(planned_station: Res<PlannedStation>) -> bool {
    planned_station.build_order.is_empty().not()
}
