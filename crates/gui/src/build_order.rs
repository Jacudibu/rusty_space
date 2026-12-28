use bevy_egui::egui::{self, CollapsingHeader, Color32, Ui};
use common::commands::BuildOrderChange;
use common::components::StationExtensions;
use common::types::queued_module::QueuedModule;
use economy::{StockPlan, StockUsage};
use game_data::{ConstructableModuleId, ConstructableModules, ItemId, ItemManifest, Tier};
use std::ops::Not;

pub const WARNING_COLOR: Color32 = Color32::ORANGE;

/// Lists all the modules which are going to be built, and those which could be added.
/// Some modules can't be built everywhere, `is_available` decides which ones are possible.
///
/// # Returns
/// The change requested by the user, if there is any.
#[must_use]
pub fn draw_build_order_editor(
    ui: &mut Ui,
    modules: &ConstructableModules,
    is_available: impl Fn(&ConstructableModuleId) -> bool,
    build_order: &[QueuedModule],
    modules_in_progress: usize,
) -> Option<BuildOrderChange> {
    let mut result = None;

    ui.strong("Build Order");
    for (index, QueuedModule { id, module }) in build_order.iter().enumerate() {
        // Modules might be finished while the mouse button is held down, and the next one takes their place
        ui.push_id(("build_order", id), |ui| {
            ui.horizontal(|ui| {
                let is_in_progress = index < modules_in_progress;
                let can_be_moved = index > modules_in_progress;
                if ui
                    .add_enabled(can_be_moved, egui::Button::new("⬆").small())
                    .clicked()
                {
                    result = Some(BuildOrderChange::MoveForward(*id));
                }
                if ui
                    .add_enabled(is_in_progress.not(), egui::Button::new("x").small())
                    .clicked()
                {
                    result = Some(BuildOrderChange::Remove(*id));
                }
                ui.label(format!("{}. {}", index + 1, modules.name(module)));
            });
        });
    }

    ui.strong("Available Modules");
    for tier in Tier::ALL {
        // The first one is all that players are able to build at the start
        let header = CollapsingHeader::new(format!("{tier}: {}", tier.name()));
        header.default_open(tier == Tier::T0).show(ui, |ui| {
            for (id, name) in modules.of_tier(tier) {
                let button = egui::Button::new(format!("+ {name}")).small();
                let button = ui.add_enabled(is_available(&id), button);
                if button
                    .on_disabled_hover_text("Only works in sectors with a star")
                    .clicked()
                {
                    result = Some(BuildOrderChange::Add(id));
                }
            }
        });
    }

    result
}

/// Describes what the station is going to be capable of once all planned modules have been built.
/// The plan should already contain them as well.
pub fn draw_expected_result(
    ui: &mut Ui,
    items: &ItemManifest,
    modules: &ConstructableModules,
    plan: &StockPlan,
    extensions: &StationExtensions,
    build_order: &[QueuedModule],
) {
    ui.strong("Once everything is built");

    let planned_modules = build_order.iter().map(|x| x.module);
    let extensions = extensions.clone().with_modules(planned_modules);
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

    let name = |item: ItemId| items[item].name.as_str();
    let traded = plan.items().filter(|(item, _)| !plan.is_supply(item));
    for (item, usage) in traded {
        let description = match usage {
            StockUsage::Buy => "Buys",
            StockUsage::BuyMissing => "Buys additional",
            StockUsage::Sell => "Sells",
            StockUsage::SellSurplus => "Sells surplus",
            StockUsage::Internal => "Produces its own",
        };
        ui.label(format!("{description} {}", name(item)));
    }

    // Almost every station needs these, they shouldn't distract from what's special about this one
    let supplies = plan.items().filter(|(item, _)| plan.is_supply(item));
    let mut supplies: Vec<_> = supplies.map(|(item, _)| name(item)).collect();
    supplies.sort();
    if !supplies.is_empty() {
        ui.label(format!("Buys for its workers: {}", supplies.join(", ")));
    }
}
