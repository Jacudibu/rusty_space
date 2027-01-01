use crate::icon_editor::draw_ship_icon;
use crate::selection::role::name_of_default_role;
use crate::ship_templates::draft::{Draft, DraftId};
use crate::ship_templates::preview::EditableShipTemplates;
use crate::ship_templates::{DesignContext, ShipTemplateWindow, draw_row, open_icon_editor, stats};
use bevy_egui::egui::{self, Align, ComboBox, Grid, Layout, RichText, ScrollArea, Slider, Ui};
use common::components::ShipIcon;
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
use game_data::{ShipHullId, ShipSize};

const ICON_SIZE: f32 = 20.0;
const HULL_ICON_SIZE: f32 = 26.0;
const HULLS_PER_ROW: usize = 3;
const HULL_HEIGHT: f32 = 60.0;
/// Everything below the list. The list gets whatever is left.
const SETTINGS_HEIGHT: f32 = 350.0;

/// Lists everything that can be ordered at a shipyard. Below that is everything about the selected one that isn't part of
/// the ship itself.
pub fn draw(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &[(ShipTemplateId, ShipDesign)],
    editable_templates: &mut EditableShipTemplates,
) {
    let height = (ui.available_height() - SETTINGS_HEIGHT).max(80.0);
    ScrollArea::vertical()
        .id_salt("templates")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show(ui, |ui| draw_templates(ui, context, window, templates));
    draw_buttons(ui, context, window, editable_templates);
    ui.separator();
    draw_settings(ui, context, window);
}

struct Row<'a> {
    id: DraftId,
    name: &'a str,
    hull: ShipHullId,
    icon: &'a ShipIcon,
    is_changed: bool,
    ships: u32,
}

fn draw_templates(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &[(ShipTemplateId, ShipDesign)],
) {
    let ships = context.count_ships();
    let row_of = |draft: &'_ Draft| (draft.id, draft.is_changed());
    let mut clicked = None;
    let existing = templates.iter().map(|(id, design)| {
        let draft = window.drafts.iter();
        let draft = { draft }.find(|x| x.id == DraftId::Template(*id));
        let ships = ships.get(id).copied().unwrap_or_default();
        match draft {
            Some(draft) => Row {
                ships,
                ..draft_row(draft, row_of(draft).1)
            },
            None => Row {
                id: DraftId::Template(*id),
                name: &design.name,
                hull: design.hull,
                icon: &design.icon,
                is_changed: false,
                ships,
            },
        }
    });
    let new = window.drafts.iter();
    let new = new.filter(|x| matches!(x.id, DraftId::New(_)));
    for row in existing.chain(new.map(|x| draft_row(x, true))) {
        let id = match row.id {
            DraftId::Template(id) => (Some(id), 0),
            DraftId::New(number) => (None, number),
        };
        let response = draw_row(ui, id, window.selected == Some(row.id), |ui| {
            ui.horizontal(|ui| {
                let hull = context.hull_icon(row.hull);
                draw_ship_icon(ui, &context.icons, hull, row.icon, ICON_SIZE);
                let mark = if row.is_changed { " *" } else { "" };
                ui.add(egui::Label::new(format!("{}{mark}", row.name)).truncate());
                if row.ships > 0 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.weak(row.ships.to_string())
                            .on_hover_text("How many ships you have of these");
                    });
                }
            });
        });
        if response.clicked() {
            clicked = Some(row.id);
        }
    }
    if let Some(id) = clicked {
        window.select(id);
    }
}

fn draft_row(draft: &Draft, is_changed: bool) -> Row<'_> {
    Row {
        id: draft.id,
        name: draft.name(),
        hull: draft.hull,
        icon: &draft.icon,
        is_changed,
        ships: 0,
    }
}

fn draw_buttons(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &mut EditableShipTemplates,
) {
    ui.horizontal(|ui| {
        if ui.button("New Template").clicked() {
            window.add_draft(Draft::new);
        }
        let selected = window.selected;
        let draft = window.drafts.iter();
        let Some(draft) = { draft }.find(|x| Some(x.id) == selected) else {
            return;
        };
        let id = draft.id;
        if ui.button("Copy").clicked() {
            let design = draft.design(context);
            window.add_draft(|id| Draft::copy_of(id, &design));
        }
        if let DraftId::Template(template) = id {
            // The button is inside a menu, so nobody will press it by accident.
            ui.menu_button("Delete", |ui| {
                ui.label("Existing ships and orders will stay.");
                if ui.button("Delete this template").clicked() {
                    templates.change(ShipTemplateChange::Delete(template));
                    window.remove_draft(id);
                }
            });
        }
    });
}

fn draw_settings(ui: &mut Ui, context: &DesignContext, window: &mut ShipTemplateWindow) {
    let draft = window.drafts.iter_mut();
    let Some(draft) = { draft }.find(|x| Some(x.id) == window.selected) else {
        return;
    };
    ui.label("Name");
    let default_name = draft.default_name().to_string();
    let name = egui::TextEdit::singleline(&mut draft.entered_name).hint_text(default_name);
    ui.add(name.desired_width(f32::INFINITY));

    ui.label("Hull");
    draw_hulls(ui, context, draft);

    ui.label("Default Role");
    draw_role(ui, context, draft);

    draw_ammunition(ui, context, draft);

    let is_clicked = ui
        .horizontal(|ui| {
            let hull = context.hull_icon(draft.hull);
            draw_ship_icon(ui, &context.icons, hull, &draft.icon, HULL_ICON_SIZE);
            ui.button("Change Icon").clicked()
        })
        .inner;
    if is_clicked {
        open_icon_editor(window);
    }
}

fn draw_hulls(ui: &mut Ui, context: &DesignContext, draft: &mut Draft) {
    let mut hulls: Vec<_> = context.game_data.ship_hulls.iter().collect();
    hulls.sort_by_key(|(_, x)| (x.ship_size, &x.name));
    let spacing = ui.spacing().item_spacing.x;
    let width = (ui.available_width() + spacing) / HULLS_PER_ROW as f32 - spacing;
    Grid::new("hulls")
        .num_columns(HULLS_PER_ROW)
        .min_col_width(width)
        .max_col_width(width)
        .show(ui, |ui| {
            for (index, (id, hull)) in hulls.into_iter().enumerate() {
                let row = draw_row(ui, id, draft.hull == *id, |ui| {
                    ui.set_height(HULL_HEIGHT);
                    ui.vertical_centered(|ui| {
                        let icon = egui::Image::from(context.hull_icon(*id));
                        ui.add(icon.fit_to_exact_size(egui::Vec2::splat(HULL_ICON_SIZE)));
                        ui.add(egui::Label::new(RichText::new(&hull.name).small()).wrap());
                    });
                });
                if row.on_hover_text(describe_size(hull.ship_size)).clicked() {
                    draft.hull = *id;
                }
                if (index + 1) % HULLS_PER_ROW == 0 {
                    ui.end_row();
                }
            }
        });
}

fn describe_size(size: ShipSize) -> String {
    format!("Size {size:?}")
}

/// Only lists what a ship like this is able to do.
fn draw_role(ui: &mut Ui, context: &DesignContext, draft: &mut Draft) {
    let Ok((design, stats)) = draft.resolve(context) else {
        return;
    };
    let items = &context.game_data.items;
    let mut options: Vec<_> = context
        .available_roles
        .of(&stats)
        .into_iter()
        .map(|x| (name_of_default_role(items, x), x))
        .collect();
    options.sort_by(|(a, _), (b, _)| a.cmp(b));

    let mut selected = design.role;
    ComboBox::from_id_salt("role")
        .selected_text(name_of_default_role(items, selected))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (name, role) in options {
                ui.selectable_value(&mut selected, role, name);
            }
        });
    if selected != design.role {
        draft.picked_role = Some(selected);
    }
}

fn draw_ammunition(ui: &mut Ui, context: &DesignContext, draft: &mut Draft) {
    let design = draft.design(context);
    let Ok(stats) = context.stats_of(&design) else {
        return;
    };
    let space = stats.space_for_ammunition(&context.game_data.items);
    draft.ammunition = draft.ammunition.min(space);
    ui.horizontal(|ui| {
        ui.label("Ammunition");
        let guns = stats::Guns::of(context, draft.slots(context), &design.modules);
        ui.weak(guns.describe_ammunition(draft.ammunition));
    });
    ui.spacing_mut().slider_width = ui.available_width() - 60.0;
    ui.add(Slider::new(&mut draft.ammunition, 0..=space));
}
