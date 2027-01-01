use crate::ship_templates::draft::{Draft, are_the_same};
use crate::ship_templates::ship_view::color_of;
use crate::ship_templates::{DesignContext, ModuleChoice, draw_row};
use bevy_egui::egui::{self, Align, Image, Layout, RichText, ScrollArea, Ui};
use game_data::{BayKind, ShipModuleEffect, ShipModuleVersion, ShipSlotKind};

const ICON_SIZE: f32 = 24.0;

/// Everything that fits into the selected slot.
pub fn draw(
    ui: &mut Ui,
    context: &DesignContext,
    draft: &mut Draft,
    index: usize,
    is_filling_all: &mut bool,
    hovered: &mut Option<ModuleChoice>,
) {
    *hovered = None;
    let slots = draft.slots(context);
    let Some(slot) = slots.get(index) else {
        ui.weak("This hull doesn't have any slots.");
        return;
    };
    let amount = slots.iter().filter(|x| are_the_same(x, slot)).count();
    ui.horizontal(|ui| {
        let kind = ShipSlotKind::from(slot.kind);
        ui.heading(format!("{kind:?} Slot ({:?})", slot.size));
        if amount > 1 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(is_filling_all, format!("Change all {amount} of them"))
                    .on_hover_text("Ctrl+click does the same");
            });
        }
    });

    let current = draft.modules(context)[index];
    let is_for_all = *is_filling_all || ui.input(|x| x.modifiers.command);
    let mut modules: Vec<_> = context
        .game_data
        .ship_modules
        .iter()
        .filter_map(|(id, module)| Some((*id, module, module.version_for(slot)?)))
        .collect();
    modules.sort_by_key(|(_, module, _)| &module.name);

    let mut chosen = None;
    ScrollArea::vertical()
        .id_salt("modules")
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut choose = |module, response: egui::Response| {
                let choice = ModuleChoice { module, is_for_all };
                if response.clicked() {
                    chosen = Some(choice);
                }
                if response.hovered() {
                    *hovered = Some(choice);
                }
            };
            let empty = draw_row(ui, "empty", current.is_none(), |ui| {
                ui.label("Empty");
            });
            choose(None, empty);
            for (id, module, version) in modules {
                let row = draw_row(ui, id, current == Some(id), |ui| {
                    ui.horizontal(|ui| {
                        let image = Image::from(context.icons.ship_modules[&id]);
                        let image = image.tint(color_of(&version.effect));
                        ui.add(image.fit_to_exact_size(egui::Vec2::splat(ICON_SIZE)));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(RichText::new(&module.name).strong());
                            ui.small(describe(version));
                        });
                    });
                });
                choose(Some(id), row);
            }
        });
    if let Some(choice) = chosen {
        draft.choose(context, index, choice);
    }
}

fn describe(version: &ShipModuleVersion) -> String {
    let effect = match version.effect {
        ShipModuleEffect::Gun {
            damage,
            range,
            cooldown,
            ammunition,
            ..
        } => {
            let seconds = cooldown as f32 / 1000.0;
            let shot = if seconds == 1.0 {
                format!("{damage} damage every second")
            } else {
                format!("{damage} damage every {seconds} seconds")
            };
            let ammunition = match ammunition {
                0 => "no ammunition".to_string(),
                _ => format!("{ammunition} ammunition per shot"),
            };
            format!("{shot}, range {range}, {ammunition}")
        }
        ShipModuleEffect::MineAsteroids(strength) => format!("Mines {strength} ore per second"),
        ShipModuleEffect::HarvestGas(strength) => format!("Harvests {strength} gas per second"),
        ShipModuleEffect::Construct(strength) => format!("+{strength} build power"),
        ShipModuleEffect::TugWrecks => "Hauls wrecks to recycling stations".to_string(),
        ShipModuleEffect::Shield(strength) => format!("+{strength} shield"),
        ShipModuleEffect::Armor(strength) => format!("+{strength} hull"),
        ShipModuleEffect::Engine(percentage) => format!("+{percentage}% speed and acceleration"),
        ShipModuleEffect::Thrusters(percentage) => format!("+{percentage}% turning"),
        ShipModuleEffect::Bay { kind, capacity } => match kind {
            BayKind::Everything => format!("+{capacity} cargo"),
            BayKind::Ore => format!("+{capacity} cargo, only for ore"),
            BayKind::Gas => format!("+{capacity} cargo, only for gas"),
        },
    };
    format!("{effect}, weight {}", version.weight)
}
