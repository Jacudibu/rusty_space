use crate::station_window::building_table;
use crate::station_window::draft::{Draft, PlanContext, build_order};
use crate::station_window::{DECREASE_COLOR, INCREASE_COLOR, WARNING_COLOR, format_number};
use bevy_egui::egui::{self, Align, Layout, RichText, Ui};
use common::components::Workforce;
use common::constants::ENERGY_CELLS_PER_MODULE_AND_MINUTE;
use common::types::module_plan::ModulePlan;
use economy::StockUsage;
use game_data::{ConstructableModuleId, ItemId, ModuleKind, ModuleLine, SPACEPORT_ID, Tier};
use std::collections::BTreeMap;

const COLUMN_WIDTH: f32 = 330.0;
const COLUMN_DISTANCE: f32 = 20.0;

/// What the station is going to be capable of once everything has been built, and what it takes to get there.
/// Without a workforce, new workers get everything they want.
pub fn draw_overview(
    ui: &mut Ui,
    context: &PlanContext,
    workforce: Option<&Workforce>,
    draft: &mut Draft,
) {
    let plan = draft.plan(context);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(COLUMN_WIDTH);
            draw_balance(ui, context, workforce, draft, &plan);
        });
        ui.add_space(COLUMN_DISTANCE);
        ui.vertical(|ui| {
            ui.set_width(COLUMN_WIDTH);
            draw_build_order(ui, context, draft, &plan);
            draw_required_materials(ui, context, &plan);
            // Generators don't care about buildings
            if context.planet.is_none() {
                draw_energy(ui, &plan);
            }
        });
    });
}

fn draw_balance(
    ui: &mut Ui,
    context: &PlanContext,
    workforce: Option<&Workforce>,
    draft: &mut Draft,
    plan: &ModulePlan,
) {
    let data = &context.context.game_data;
    let amounts = plan.amounts();
    ui.strong("Once everything is built, per minute")
        .on_hover_text("Happy workers are faster than that");

    let has = |is_same_kind: fn(&ConstructableModuleId) -> bool| amounts.keys().any(is_same_kind);
    let is_station = context.planet.is_none();
    if is_station && !has(|x| matches!(x, ConstructableModuleId::StorageModule(_))) {
        ui.colored_label(
            WARNING_COLOR,
            "No storage, so it can't produce or trade anything",
        );
    }
    if is_station && !has(|x| matches!(x, ConstructableModuleId::DockingModule(_))) {
        ui.colored_label(WARNING_COLOR, "No docking bay, so ships can't trade here");
    }

    let balance = context.rates(amounts.clone()).balance();
    let lines = context.lines();
    for (item, amount) in &balance {
        ui.push_id(item, |ui| {
            ui.horizontal(|ui| {
                if let Some(icon) = context.context.icons.items.get(item) {
                    ui.add(*icon);
                }
                let is_sold = *amount > 0.0;
                let name = &data.items[*item].name;
                ui.label(format!("{} {name}", if is_sold { "Sells" } else { "Buys" }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let color = if is_sold {
                        INCREASE_COLOR
                    } else {
                        DECREASE_COLOR
                    };
                    ui.colored_label(color, format_number(amount.abs()));
                    if !is_sold
                        && let Some((module, amount)) =
                            find_producer(context, &lines, *item, -amount)
                    {
                        let button = ui.small_button("Make it here");
                        let button = if is_station {
                            button
                        } else {
                            button.on_hover_ui(|ui| {
                                let name = context.context.modules.name(&module);
                                ui.label(format!("{amount} x {name}, the first one costs:"));
                                building_table::draw_costs(ui, context, plan, &module);
                            })
                        };
                        if button.clicked() {
                            draft.set_amount(context, module, plan.amount(&module) + amount);
                        }
                    }
                });
            });
        });
    }

    draw_other_demand(ui, context, workforce, &amounts, &balance);
    if !is_station {
        let text =
            "The spaceport always keeps some energy cells, because ships need them to launch.";
        ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
    }
}

/// The simplest module which is able to make enough on its own. If there is none, it takes several of the best ones.
fn find_producer(
    context: &PlanContext,
    lines: &[ModuleLine],
    item: ItemId,
    required: f32,
) -> Option<(ConstructableModuleId, u32)> {
    let output = |module: ConstructableModuleId| context.rates([(module, 1)]).made(&item);
    let lines = lines.iter().filter(|x| match x.kind {
        ModuleKind::Production(product) => product == item,
        // Nobody needs another one just for a few energy cells
        ModuleKind::PlanetBuilding(id) => id != SPACEPORT_ID,
        ModuleKind::Shipyard | ModuleKind::Storage | ModuleKind::DockingBay => false,
    });
    let available = lines.flat_map(|x| x.tiers.iter().flatten().copied());
    let mut available: Vec<_> = available
        .filter(|x| context.check(x).is_ok() && output(*x) > 0.0)
        .collect();
    available.sort_by(|a, b| output(*a).total_cmp(&output(*b)));
    let mut available = available
        .into_iter()
        .map(|x| (x, (required / output(x)).ceil().max(1.0) as u32))
        .collect::<Vec<_>>()
        .into_iter();
    let is_enough = |(_, amount): &(ConstructableModuleId, u32)| *amount == 1;
    available
        .clone()
        .find(is_enough)
        .or_else(|| available.next_back())
}

/// Nobody knows how much of this is needed per minute, because it depends on orders and on the mood of the workers.
fn draw_other_demand(
    ui: &mut Ui,
    context: &PlanContext,
    workforce: Option<&Workforce>,
    amounts: &BTreeMap<ConstructableModuleId, u32>,
    balance: &[(ItemId, f32)],
) {
    let conditions = context.conditions;
    let context = context.context;
    let modules = amounts
        .iter()
        .flat_map(|(module, amount)| std::iter::repeat_n(*module, *amount as usize));
    let plan = context
        .stock_planner
        .create_plan(None, None, workforce, conditions, modules);

    let names = |is_supply: bool| {
        let items = plan.items().filter(|(item, usage)| {
            plan.is_supply(item) == is_supply
                && matches!(usage, StockUsage::Buy | StockUsage::BuyMissing)
                && !balance.iter().any(|(x, _)| x == item)
        });
        let mut names: Vec<_> = items
            .map(|(item, _)| context.game_data.items[item].name.as_str())
            .collect();
        names.sort();
        names.join(", ")
    };
    for (buyer, names) in [("ships", names(false)), ("workers", names(true))] {
        if !names.is_empty() {
            ui.label(format!("Buys for its {buyer}: {names}"));
        }
    }
}

/// Modules of the same kind are always built together, so they only need a single row.
fn draw_build_order(ui: &mut Ui, context: &PlanContext, draft: &mut Draft, plan: &ModulePlan) {
    let modules = &context.context.modules;
    let lines = context.lines();
    let find_line = |kind| lines.iter().find(|x| x.kind == kind);
    let replaced = plan.replaced(|x| modules.kind(x));
    let torn_down = plan.torn_down_right_away(|x| modules.kind(x));

    ui.strong("Build Order");
    let order = build_order(plan, modules);
    if order.is_empty() {
        ui.label("There's nothing to build");
    }
    for (index, line) in order.iter().filter_map(|x| find_line(*x)).enumerate() {
        let queued = |id: &_| {
            let build_order = plan.build_order().iter();
            build_order.filter(|x| x.module == *id).count() as u32
        };
        let mut text = match line.kind {
            // There are no tiers, so there's nothing to replace either
            ModuleKind::PlanetBuilding(_) => list_buildings(line, queued),
            _ => format!("{}: build {}", line.name, list(line, queued)),
        };
        let replaced = list(line, |x| replaced.get(x).copied().unwrap_or(0));
        if !replaced.is_empty() {
            text += &format!(", then tear down {replaced}");
        }

        ui.push_id(line.kind, |ui| {
            ui.horizontal(|ui| {
                // Nobody is able to overtake what's already under construction
                let is_in_progress = plan.modules_in_progress() > 0;
                let first = usize::from(is_in_progress);
                let next = order.get(index + 1).filter(|_| index >= first);
                let button = egui::Button::new("⬆").small();
                let button = ui.add_enabled(index > first, button);
                if button.on_hover_text("Build this earlier").clicked() {
                    draft.move_forward(context, line.kind);
                }
                let button = egui::Button::new("⬇").small();
                let button = ui.add_enabled(next.is_some(), button);
                if button.on_hover_text("Build this later").clicked()
                    && let Some(next) = next
                {
                    draft.move_forward(context, *next);
                }
                if index == 0 && is_in_progress {
                    text += &format!(" ({:.0} % of the first one)", context.progress * 100.0);
                }
                ui.add(egui::Label::new(text).wrap());
            });
        });
    }

    if !torn_down.is_empty() {
        ui.strong("Torn Down Right Away")
            .on_hover_text("Everything they were made of is lost. Goods and docked ships stay.");
        for line in &lines {
            let amount = |x: &_| torn_down.get(x).copied().unwrap_or(0);
            let text = list(line, amount);
            if text.is_empty() {
                continue;
            }
            ui.label(match line.kind {
                ModuleKind::PlanetBuilding(_) => list_buildings(line, amount),
                _ => format!("{}: {text}", line.name),
            });
        }
    }
}

/// Something like "2 x Farm".
fn list_buildings(line: &ModuleLine, amount: impl Fn(&ConstructableModuleId) -> u32) -> String {
    let amount: u32 = line.tiers.iter().flatten().map(amount).sum();
    format!("{amount} x {}", line.name)
}

/// Something like "2 x T0 and 1 x T1", or nothing at all.
fn list(line: &ModuleLine, amount: impl Fn(&ConstructableModuleId) -> u32) -> String {
    let modules = Tier::ALL.into_iter().zip(&line.tiers);
    let amounts = modules.filter_map(|(tier, module)| Some((tier, amount(module.as_ref()?))));
    let texts: Vec<_> = amounts
        .filter(|(_, amount)| *amount > 0)
        .map(|(tier, amount)| format!("{amount} x {tier}"))
        .collect();
    texts.join(" and ")
}

fn draw_required_materials(ui: &mut Ui, context: &PlanContext, plan: &ModulePlan) {
    // Whatever is under construction already has some of them
    let missing = plan.build_order().iter().skip(plan.modules_in_progress());
    // Everything else is already there by then, no matter whether somebody wants to tear something down
    let total: u32 = plan.amounts().values().sum();
    let costs = context.costs_after(total.saturating_sub(missing.len() as u32));
    let materials = context
        .context
        .modules
        .required_materials(missing.map(|x| x.module), costs);
    if materials.is_empty() {
        return;
    }

    ui.strong("Required Materials");
    egui::Grid::new("materials").show(ui, |ui| {
        for (index, (item, amount)) in materials.into_iter().enumerate() {
            ui.horizontal(|ui| {
                if let Some(icon) = context.context.icons.items.get(&item) {
                    ui.add(*icon);
                }
                let name = &context.context.game_data.items[item].name;
                ui.label(format!("{amount} x {name}"));
            });
            if index % 2 == 1 {
                ui.end_row();
            }
        }
    });
}

fn draw_energy(ui: &mut Ui, plan: &ModulePlan) {
    let before = plan.amount_built() * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
    let after = plan.amounts().values().sum::<u32>() * ENERGY_CELLS_PER_MODULE_AND_MINUTE;
    if before == 0 && after == 0 {
        return;
    }
    let mut text = format!("The generator needs {after} Energy Cells per minute for these modules");
    if before != after && before > 0 {
        text += &format!(", instead of {before}");
    }
    ui.add(egui::Label::new(text + ".").wrap());
}
