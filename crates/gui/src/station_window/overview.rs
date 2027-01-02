use crate::station_window::building_table;
use crate::station_window::draft::{Direction, Draft, PlanContext};
use crate::station_window::module_table::{LOST_MATERIALS_HINT, check_less};
use crate::station_window::{DECREASE_COLOR, INCREASE_COLOR, WARNING_COLOR, format_number};
use bevy_egui::egui::{self, Align, Layout, Ui};
use common::components::Workforce;
use common::types::module_plan::ModulePlan;
use common::types::queued_module::remaining_materials;
use economy::StockUsage;
use game_data::{ConstructableModuleId, ItemId, ModuleKind, ModuleLine, Tier};
use std::collections::BTreeMap;

const COLUMN_WIDTH: f32 = 330.0;
const COLUMN_DISTANCE: f32 = 20.0;
/// Some stations might want to build hundreds of modules.
const MAX_ROWS: usize = 100;

/// What the station is going to be capable of once everything has been built, and what it takes to get there.
pub fn draw_overview(ui: &mut Ui, context: &PlanContext, draft: &mut Draft) {
    let plan = draft.plan(context);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(COLUMN_WIDTH);
            draw_balance(ui, context, draft, &plan);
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

fn draw_balance(ui: &mut Ui, context: &PlanContext, draft: &mut Draft, plan: &ModulePlan) {
    let data = &context.context.game_data;
    let amounts = plan.amounts();
    ui.strong("Once everything is built, per minute")
        .on_hover_text(describe_happiness(context));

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

    draw_other_demand(ui, context, &amounts, &balance);
}

fn describe_happiness(context: &PlanContext) -> String {
    let happiness = context.workforce.map_or(0, |x| x.happiness);
    let percent = happiness * 100 / Workforce::MAX_HAPPINESS;
    format!("As fast as the workers are right now, they are {percent} % happy")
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
        ModuleKind::PlanetBuilding(_) => true,
        ModuleKind::Shipyard
        | ModuleKind::Storage
        | ModuleKind::DockingBay
        | ModuleKind::Defense(_)
        | ModuleKind::Recycling => false,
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
    amounts: &BTreeMap<ConstructableModuleId, u32>,
    balance: &[(ItemId, f32)],
) {
    let conditions = context.conditions;
    // New workers get everything they want
    let workforce = context.workforce;
    let context = context.context;
    let modules = amounts
        .iter()
        .flat_map(|(module, amount)| std::iter::repeat_n(*module, *amount as usize));
    let plan = context.stock_planner.create_plan(
        Some(context.faction.faction_id),
        None,
        None,
        None,
        workforce,
        conditions,
        modules,
    );

    let names = |is_supply: bool| {
        let items = plan.items().filter(|(item, usage)| {
            plan.is_supply(item) == is_supply
                && matches!(
                    usage,
                    StockUsage::Buy | StockUsage::BuyMissing | StockUsage::Balance
                )
                && !balance.iter().any(|(x, _)| x == item)
        });
        let mut names: Vec<_> = items
            .map(|(item, _)| context.game_data.items[item].name.as_str())
            .collect();
        names.sort();
        names.join(", ")
    };
    let has_shipyard =
        (amounts.keys()).any(|x| matches!(x, ConstructableModuleId::ShipyardModule(_)));
    let has_turrets = (amounts.keys()).any(|x| context.modules.turrets_of(x).is_some());
    let has_recycling =
        (amounts.keys()).any(|x| matches!(x, ConstructableModuleId::RecyclingModule(_)));
    let buyers = [
        (has_shipyard, "ships"),
        (has_turrets, "turrets"),
        (has_recycling, "recycling"),
    ];
    let buyers: Vec<_> = (buyers.iter())
        .filter_map(|(is_there, name)| is_there.then_some(*name))
        .collect();
    let buyers = buyers.join(" and ");
    for (buyer, names) in [(buyers.as_str(), names(false)), ("workers", names(true))] {
        if !names.is_empty() {
            ui.label(format!("Buys for its {buyer}: {names}"));
        }
    }
}

/// One row for each module, so players are able to build something else in between.
fn draw_build_order(ui: &mut Ui, context: &PlanContext, draft: &mut Draft, plan: &ModulePlan) {
    let modules = &context.context.modules;
    let lines = context.lines();
    let replaced = plan.replaced(|x| modules.kind(x));
    let torn_down = plan.torn_down_right_away(|x| modules.kind(x));

    ui.strong("Build Order");
    let order = plan.build_order();
    if let Some(progress) = context.repairs {
        ui.label(format!("Repairs, {:.0} % done", progress * 100.0))
            .on_hover_text("Builders do this first");
    } else if order.is_empty() {
        ui.label("There's nothing to build");
    }
    // Old modules are gone once the last one of their kind is done
    let last_of_kind: BTreeMap<_, _> = order
        .iter()
        .enumerate()
        .map(|(index, x)| (modules.kind(&x.module), index))
        .collect();
    for (index, queued) in order.iter().enumerate().take(MAX_ROWS) {
        let mut text = modules.name(&queued.module);
        if queued.is_started() {
            let required = modules.get(&queued.module);
            let required = required.map_or(0, |x| x.required_build_power).max(1);
            text += &format!(", {:.0} % done", queued.progress / required as f32 * 100.0);
        }
        let kind = modules.kind(&queued.module);
        if last_of_kind.get(&kind) == Some(&index)
            && let Some(line) = lines.iter().find(|x| Some(x.kind) == kind)
        {
            let replaced = list(line, |x| replaced.get(x).copied().unwrap_or(0));
            if !replaced.is_empty() {
                text += &format!(", then tear down {replaced}");
            }
        }

        ui.push_id(index, |ui| {
            ui.horizontal(|ui| {
                for (arrow, hint, direction) in [
                    (
                        "⬆",
                        "Build this earlier\nCtrl + click to build it first",
                        Direction::Earlier,
                    ),
                    (
                        "⬇",
                        "Build this later\nCtrl + click to build it last",
                        Direction::Later,
                    ),
                ] {
                    let can_be_moved = direction.find_target(order, index).is_some();
                    let button = ui.add_enabled(can_be_moved, egui::Button::new(arrow).small());
                    if button.on_hover_text(hint).clicked() {
                        let is_past_everything = ui.input(|x| x.modifiers.command);
                        draft.move_module(context, index, direction, is_past_everything);
                    }
                }
                let can_be_removed = check_less(context, draft, plan, &queued.module);
                let button = egui::Button::new("x").small();
                let button = ui.add_enabled(can_be_removed.is_ok(), button);
                if button
                    .on_hover_ui(|ui| {
                        ui.label("Don't build this");
                        if queued.is_started() {
                            ui.colored_label(WARNING_COLOR, LOST_MATERIALS_HINT);
                        }
                    })
                    .on_disabled_hover_text(can_be_removed.err().unwrap_or_default())
                    .clicked()
                {
                    draft.remove_module(context, index);
                }
                ui.add(egui::Label::new(text).wrap());
            });
        });
    }
    if order.len() > MAX_ROWS {
        ui.weak(format!("And {} more", order.len() - MAX_ROWS));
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
    let build_order = plan.build_order();
    // Everything else is already there by then, no matter whether somebody wants to tear something down
    let total: u32 = plan.amounts().values().sum();
    let costs = context.costs_after(total.saturating_sub(build_order.len() as u32));
    let materials = remaining_materials(build_order, costs, &context.context.modules);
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
    let (before, after) = (plan.energy_built(), plan.energy());
    if before == 0 && after == 0 {
        return;
    }
    let mut text = format!("The generator needs {after} Energy Cells per minute for these modules");
    if before != after && before > 0 {
        text += &format!(", instead of {before}");
    }
    ui.add(egui::Label::new(text + ".").wrap());
}
