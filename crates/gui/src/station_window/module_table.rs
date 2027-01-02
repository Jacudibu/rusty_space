use crate::icons::Icon;
use crate::station_window::draft::{Draft, PlanContext};
use crate::station_window::{WARNING_COLOR, building_table, change_color, format_number};
use bevy_egui::egui::{self, Align, Button, Direction, Layout, RichText, Sense, Ui, UiBuilder};
use common::components::IconPicture;
use common::constants::MAX_AMOUNT_OF_A_MODULE;
use common::types::module_plan::ModulePlan;
use game_data::{ConstructableModuleId, ModuleKind, ModuleLine, Tier};

pub(super) const ROW_HEIGHT: f32 = 24.0;
/// Wide enough for something like "10 ➡ 12", so nothing moves while players change it.
const AMOUNT_WIDTH: f32 = 56.0;
pub(super) const CELL_WIDTH: f32 = AMOUNT_WIDTH + 56.0;
const NAME_WIDTH: f32 = 170.0;
pub(super) const UNDO_WIDTH: f32 = 56.0;
const OUTPUT_WIDTH: f32 = 160.0;

/// How many modules are added or removed at once while the player holds down Ctrl.
const LARGE_STEP: u32 = 5;
const LARGE_STEP_HINT: &str = "Ctrl + click for 5 at once";
pub(super) const LOST_MATERIALS_HINT: &str =
    "It's already under construction, so everything it has used so far is lost";

/// Every station needs these.
fn is_always_there(kind: ModuleKind) -> bool {
    matches!(kind, ModuleKind::Storage | ModuleKind::DockingBay)
}

/// One row for each kind of module the station has or is going to have, and one column for each tier.
/// Rows stay where they are until the player removes them, even if there aren't any modules left.
pub fn draw_modules(ui: &mut Ui, context: &PlanContext, draft: &mut Draft) {
    let lines = context.lines();
    let plan = draft.plan(context);
    let (shown, missing): (Vec<&ModuleLine>, Vec<&ModuleLine>) = lines.iter().partition(|line| {
        let mut modules = line.tiers.iter().flatten();
        is_always_there(line.kind)
            || draft.has_row(line)
            || modules.any(|x| context.base.built(x) + context.base.amount(x) > 0)
    });

    egui::Grid::new("modules")
        .striped(true)
        .min_row_height(ROW_HEIGHT)
        .show(ui, |ui| {
            // Nothing should move as soon as there are any rows
            left_aligned(ui, NAME_WIDTH, |ui| {
                ui.strong("Module");
            });
            for tier in Tier::ALL {
                centered(ui, CELL_WIDTH, |ui| {
                    ui.strong(tier.to_string()).on_hover_text(tier.name());
                });
            }
            right_aligned(ui, OUTPUT_WIDTH, |ui| {
                ui.strong("Per Minute");
            });
            left_aligned(ui, UNDO_WIDTH, |_| {});
            ui.end_row();

            // Whatever makes the station special comes first
            let mut shown = shown;
            shown.sort_by_key(|x| match x.kind {
                ModuleKind::Production(_) => 0,
                ModuleKind::Shipyard => 1,
                ModuleKind::Recycling => 2,
                ModuleKind::Defense(_) => 3,
                ModuleKind::DockingBay => 4,
                ModuleKind::Storage => 5,
                ModuleKind::PlanetBuilding(_) => 6,
            });
            for line in shown {
                ui.push_id(line.kind, |ui| draw_name(ui, context, line));
                for (tier, module) in Tier::ALL.into_iter().zip(&line.tiers) {
                    match module {
                        Some(module) => draw_amount(ui, context, draft, &plan, module),
                        None => centered(ui, CELL_WIDTH, |ui| {
                            ui.weak("-")
                                .on_hover_text(format!("There are no {tier} modules for this"));
                        }),
                    }
                }
                right_aligned(ui, OUTPUT_WIDTH, |ui| draw_output(ui, context, line, &plan));
                draw_undo(ui, context, draft, line, is_always_there(line.kind));
                ui.end_row();
            }
        });

    ui.menu_button("+ Add Module", |ui| {
        egui::ScrollArea::vertical()
            .max_height(MISSING_HEIGHT)
            .min_scrolled_height(MISSING_HEIGHT)
            .show(ui, |ui| draw_missing(ui, context, draft, &missing));
    });
}

/// Gets rid of everything the player has changed about this line, or of the line itself if there's nothing in it.
pub(super) fn draw_undo(
    ui: &mut Ui,
    context: &PlanContext,
    draft: &mut Draft,
    line: &ModuleLine,
    is_always_there: bool,
) {
    left_aligned(ui, UNDO_WIDTH, |ui| {
        let mut modules = line.tiers.iter().flatten();
        let was_there = modules.any(|x| context.base.amount(x) > 0);
        let text = if was_there || is_always_there {
            draft.is_changed(context, line).then_some("Undo")
        } else {
            Some("Remove")
        };
        if text.is_some_and(|x| ui.small_button(x).clicked()) {
            draft.undo(context, line);
        }
    });
}

/// Everything has the same height, so all cells of a row are aligned to each other.
fn draw_cell(ui: &mut Ui, width: f32, layout: Layout, content: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::hover());
    content(&mut ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)));
}

pub(super) fn centered(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    let layout = Layout::centered_and_justified(Direction::LeftToRight);
    draw_cell(ui, width, layout, content);
}

pub(super) fn right_aligned(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    draw_cell(ui, width, Layout::right_to_left(Align::Center), content);
}

pub(super) fn left_aligned(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    draw_cell(ui, width, Layout::left_to_right(Align::Center), content);
}

/// What it makes, the weapon it uses, or an icon of its own.
fn icon_of(context: &PlanContext, kind: ModuleKind) -> Option<Icon> {
    let icons = &context.context.icons;
    match kind {
        ModuleKind::Production(item) => icons.items.get(&item).copied(),
        ModuleKind::Defense(weapon) => icons.ship_modules.get(&weapon).copied(),
        ModuleKind::Shipyard => Some(icons.pictures[&IconPicture::Shipyard]),
        ModuleKind::Recycling => Some(icons.pictures[&IconPicture::Recycling]),
        ModuleKind::Storage => Some(icons.pictures[&IconPicture::Storage]),
        ModuleKind::DockingBay => Some(icons.pictures[&IconPicture::DockingBay]),
        // These have a table of their own
        ModuleKind::PlanetBuilding(_) => None,
    }
}

fn draw_name(ui: &mut Ui, context: &PlanContext, line: &ModuleLine) {
    left_aligned(ui, NAME_WIDTH, |ui| {
        if let Some(icon) = icon_of(context, line.kind) {
            ui.add(icon);
        }
        ui.label(line.name);
    });
}

/// How many of these modules there are, in between a button for less and another one for more of them.
pub(super) fn draw_amount(
    ui: &mut Ui,
    context: &PlanContext,
    draft: &mut Draft,
    plan: &ModulePlan,
    module: &ConstructableModuleId,
) {
    let amount = plan.amount(module);
    // It's obvious that new stations don't have anything yet
    let built = if context.is_new {
        amount
    } else {
        plan.built(module)
    };
    let name = context.context.modules.name(module);

    ui.push_id(module, |ui| {
        left_aligned(ui, CELL_WIDTH, |ui| {
            let less = check_less(context, draft, plan, module);
            let button = ui.add_enabled(less.is_ok(), Button::new("−").min_size(BUTTON_SIZE));
            let button = button.on_hover_ui(|ui| {
                ui.label(format!("One less {name}\n{LARGE_STEP_HINT}"));
                let queued = plan.build_order().iter().rfind(|x| x.module == *module);
                if queued.is_some_and(|x| x.is_started()) {
                    ui.colored_label(WARNING_COLOR, LOST_MATERIALS_HINT);
                }
            });
            if button
                .on_disabled_hover_text(less.err().unwrap_or_default())
                .clicked()
            {
                for _ in 0..step_size(ui) {
                    let plan = draft.plan(context);
                    if check_less(context, draft, &plan, module).is_err() {
                        break;
                    }
                    draft.set_amount(context, *module, plan.amount(module) - 1);
                }
            }

            centered(ui, AMOUNT_WIDTH, |ui| {
                let text = if built == amount {
                    amount.to_string()
                } else {
                    format!("{built} ➡ {amount}")
                };
                match change_color(built as f32, amount as f32) {
                    Some(color) => ui.colored_label(color, text),
                    None if amount == 0 => ui.weak(text),
                    None => ui.strong(text),
                };
            });

            let more = check_more(context, module, amount);
            let button = ui.add_enabled(more.is_ok(), Button::new("+").min_size(BUTTON_SIZE));
            let button = button.on_hover_ui(|ui| {
                ui.label(format!("One more {name}\n{LARGE_STEP_HINT}"));
                building_table::draw_costs(ui, context, plan, module);
            });
            if button
                .on_disabled_hover_text(more.err().unwrap_or_default())
                .clicked()
            {
                let amount = (amount + step_size(ui)).min(MAX_AMOUNT_OF_A_MODULE);
                draft.set_amount(context, *module, amount);
            }
        });
    });
}

fn step_size(ui: &Ui) -> u32 {
    if ui.input(|x| x.modifiers.command) {
        LARGE_STEP
    } else {
        1
    }
}

/// Enough for everything there is so far, as long as the screen isn't too small.
const MISSING_HEIGHT: f32 = 640.0;
const BUTTON_SIZE: egui::Vec2 = egui::vec2(20.0, 20.0);

/// Why it isn't possible to have one less of them.
pub(super) fn check_less(
    context: &PlanContext,
    draft: &Draft,
    plan: &ModulePlan,
    module: &ConstructableModuleId,
) -> Result<(), String> {
    let amount = plan.amount(module);
    if amount == 0 {
        return Err("There are none of these".to_string());
    }
    let mut draft = draft.clone();
    draft.set_amount(context, *module, amount - 1);
    let result = draft.plan(context).check();
    result.map_err(|x| x.to_string())
}

/// Why it isn't possible to have another one of them.
pub(super) fn check_more(
    context: &PlanContext,
    module: &ConstructableModuleId,
    amount: u32,
) -> Result<(), String> {
    context.check(module)?;
    if amount >= MAX_AMOUNT_OF_A_MODULE {
        Err("Nobody needs that many of them".to_string())
    } else {
        Ok(())
    }
}

/// What all modules within this line are able to do together, now and once everything is built.
fn draw_output(ui: &mut Ui, context: &PlanContext, line: &ModuleLine, plan: &ModulePlan) {
    let [before, after] = [ModulePlan::built, ModulePlan::amount].map(|amount| {
        let modules = line.tiers.iter().flatten();
        let modules: Vec<_> = modules.map(|x| (*x, amount(plan, x))).collect();
        output_of(context, line.kind, &modules)
    });
    let before = if context.is_new { after } else { before };
    let unit = match line.kind {
        ModuleKind::Production(_) | ModuleKind::PlanetBuilding(_) => "",
        ModuleKind::Shipyard => " x speed",
        ModuleKind::Storage => " space",
        ModuleKind::DockingBay => " ships",
        ModuleKind::Defense(_) => " damage",
        ModuleKind::Recycling => " items",
    };
    let text = format!("{}{unit}", format_number(after));
    match change_color(before, after) {
        Some(color) => {
            let text = format!("{} ➡ {text}", format_number(before));
            ui.label(RichText::new(text).color(color))
        }
        None => ui.label(text),
    };
}

fn output_of(
    context: &PlanContext,
    kind: ModuleKind,
    modules: &[(ConstructableModuleId, u32)],
) -> f32 {
    let data = &context.context.game_data;
    if let ModuleKind::Production(item) = kind {
        return context.rates(modules.iter().copied()).made(&item);
    }
    if let ModuleKind::Defense(_) = kind {
        let modules = modules.iter().filter_map(|(id, amount)| {
            let turrets = context.context.modules.turrets_of(id)?;
            Some(turrets.damage_per_minute(&data.ship_modules) * *amount as f32)
        });
        return modules.sum();
    }
    if kind == ModuleKind::Recycling {
        let modules = modules.iter().filter_map(|(id, amount)| {
            let ConstructableModuleId::RecyclingModule(id) = id else {
                return None;
            };
            let module = context.context.modules.recycling_modules.get(id)?;
            Some(module.items_per_minute() * *amount as f32)
        });
        return modules.sum();
    }
    let capacity = |module: &ConstructableModuleId| match module {
        ConstructableModuleId::ProductionModule(_)
        | ConstructableModuleId::PlanetBuilding(_)
        | ConstructableModuleId::DefenseModule(_)
        | ConstructableModuleId::RecyclingModule(_) => None,
        ConstructableModuleId::ShipyardModule(id) => {
            data.shipyard_modules.get(id).map(|x| x.build_speed)
        }
        ConstructableModuleId::StorageModule(id) => {
            data.storage_modules.get(id).map(|x| x.capacity)
        }
        ConstructableModuleId::DockingModule(id) => {
            data.docking_modules.get(id).map(|x| x.ship_capacity)
        }
    };
    let total = modules
        .iter()
        .map(|(id, amount)| capacity(id).unwrap_or(0) as f32 * *amount as f32);
    let total: f32 = total.sum();
    match kind {
        ModuleKind::Shipyard => total * context.speed(),
        _ => total,
    }
}

/// Everything the station doesn't have yet. Only adds an empty row, so players are able to start with any tier.
fn draw_missing(ui: &mut Ui, context: &PlanContext, draft: &mut Draft, missing: &[&ModuleLine]) {
    for line in missing {
        ui.horizontal(|ui| {
            if let Some(icon) = icon_of(context, line.kind) {
                ui.add(icon);
            }
            // It's enough if one of the tiers can be built
            let tiers = line.tiers.iter().flatten();
            let results = tiers.map(|x| check_more(context, x, 0));
            let result = results.reduce(|a, b| a.or(b)).unwrap_or(Ok(()));
            let button = ui.add_enabled(result.is_ok(), Button::new(line.name));
            if button
                .on_disabled_hover_text(result.err().unwrap_or_default())
                .clicked()
            {
                draft.add_row(line);
                ui.close();
            }
        });
    }
}
