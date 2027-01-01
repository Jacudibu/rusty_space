use crate::selection::role::name_of_default_role;
use crate::ship_templates::editor::Draft;
use crate::ship_templates::preview::EditableShipTemplates;
use crate::ship_templates::{DesignContext, ShipTemplateWindow};
use bevy_egui::egui::{Grid, Ui};
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
use std::collections::BTreeMap;

/// Something the player wants to do with one of the templates.
enum Action {
    Edit,
    Copy,
    Delete,
}

/// Lists everything that can be ordered at a shipyard.
pub fn draw_templates(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &mut EditableShipTemplates,
) {
    let mut change = None;
    ui.heading("Ship Templates");
    Grid::new("ship_templates").striped(true).show(ui, |ui| {
        for title in ["Name", "Hull", "Equipment", "Default Role"] {
            ui.strong(title);
        }
        ui.end_row();

        for (id, template) in templates.available() {
            let design = &template.latest().design;
            draw_design(ui, context, design);
            match draw_buttons(ui, id) {
                Some(Action::Edit) => window.draft = Some(Draft::of(id, design)),
                Some(Action::Copy) => window.draft = Some(Draft::copy_of(id, design)),
                Some(Action::Delete) => change = Some(ShipTemplateChange::Delete(id)),
                None => {}
            }
            ui.end_row();
        }
    });
    if let Some(change) = change {
        templates.change(change);
    }

    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("New Template").clicked() {
            window.draft = Some(Draft::default());
        }
        if ui.button("Close (T)").clicked() {
            window.is_open = false;
        }
    });
}

fn draw_design(ui: &mut Ui, context: &DesignContext, design: &ShipDesign) {
    ui.horizontal(|ui| {
        ui.add(context.icons.ship_hulls[&design.hull]);
        ui.label(&design.name);
    });
    ui.label(&context.game_data.ship_hulls[design.hull].name);
    ui.label(describe_equipment(context, design));
    ui.label(name_of_default_role(&context.game_data.items, design.role));
}

fn describe_equipment(context: &DesignContext, design: &ShipDesign) -> String {
    let mut amounts = BTreeMap::<_, u32>::new();
    for module in design.modules.iter().flatten() {
        let name = &context.game_data.ship_modules[*module].name;
        *amounts.entry(name).or_default() += 1;
    }
    if amounts.is_empty() {
        return "-".to_string();
    }
    let amounts: Vec<_> = amounts
        .into_iter()
        .map(|(name, amount)| format!("{amount} x {name}"))
        .collect();
    amounts.join(", ")
}

fn draw_buttons(ui: &mut Ui, id: ShipTemplateId) -> Option<Action> {
    let mut result = None;
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("Edit").clicked() {
                result = Some(Action::Edit);
            }
            if ui.small_button("Copy").clicked() {
                result = Some(Action::Copy);
            }
            // The button is inside a menu, so nobody will press it by accident.
            ui.menu_button("Delete", |ui| {
                ui.label("Existing ships and orders will stay.");
                if ui.button("Delete this template").clicked() {
                    result = Some(Action::Delete);
                }
            });
        });
    });
    result
}
