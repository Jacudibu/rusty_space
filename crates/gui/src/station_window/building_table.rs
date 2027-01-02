use crate::station_window::draft::{Draft, PlanContext};
use crate::station_window::module_table::{
    CELL_WIDTH, ROW_HEIGHT, centered, check_more, draw_amount, draw_undo, left_aligned,
    right_aligned,
};
use crate::station_window::{DECREASE_COLOR, INCREASE_COLOR, change_color, format_number};
use bevy::color::Color;
use bevy_egui::egui::{self, Button, RichText, Ui};
use common::components::{IconPicture, IconSign};
use common::constants::COLONY_BUILD_POWER;
use common::types::module_plan::ModulePlan;
use game_data::{
    ConstructableModuleId, ENERGY_CELL_ITEM_ID, ItemId, ModuleKind, ModuleLine,
    PlanetBuildingCategory, PlanetBuildingData, PlanetBuildingKind, UpgradeEffect,
};

const NAME_WIDTH: f32 = 180.0;
const ENERGY_COLOR: Color = Color::srgb(1.0, 0.85, 0.2);
const ENERGY_WIDTH: f32 = 110.0;
const OUTPUT_WIDTH: f32 = 190.0;
const BUTTONS_PER_ROW: usize = 3;
const BUTTON_SIZE: egui::Vec2 = egui::vec2(210.0, 24.0);
/// It starts below the name of the building.
const REASON_INDENTATION: f32 = 28.0;
/// It's a popup, so it shouldn't be larger than the window.
const MISSING_HEIGHT: f32 = 500.0;

/// Almost every colony needs some of these.
fn is_always_there(building: &PlanetBuildingData) -> bool {
    matches!(
        building.kind,
        PlanetBuildingKind::Spaceport { .. }
            | PlanetBuildingKind::Storage { .. }
            | PlanetBuildingKind::SolarPower { .. }
    )
}

/// These don't belong to any category.
fn is_infrastructure(building: &PlanetBuildingData) -> bool {
    matches!(
        building.kind,
        PlanetBuildingKind::Spaceport { .. } | PlanetBuildingKind::Storage { .. }
    )
}

struct Building<'a> {
    id: ConstructableModuleId,
    line: &'a ModuleLine<'a>,
    data: &'a PlanetBuildingData,
}

/// One row for each kind of building the colony has or is going to have. There are no tiers on planets.
/// Rows stay where they are until the player removes them, even if there aren't any buildings left.
pub fn draw_buildings(ui: &mut Ui, context: &PlanContext, draft: &mut Draft) {
    let lines = context.lines();
    let plan = draft.plan(context);
    let mut buildings: Vec<_> = lines
        .iter()
        .filter_map(|line| {
            let ModuleKind::PlanetBuilding(id) = line.kind else {
                return None;
            };
            Some(Building {
                id: ConstructableModuleId::PlanetBuilding(id),
                line,
                data: context.context.game_data.planet_buildings.get(&id)?,
            })
        })
        .collect();
    // They are already sorted by their name. Those that every colony needs are the last ones, unless they also produce something.
    buildings.sort_by_key(|x| (is_infrastructure(x.data), x.data.category));
    let has_row = |draft: &Draft, building: &Building| {
        is_always_there(building.data)
            || draft.has_row(building.line)
            || context.base.built(&building.id) + context.base.amount(&building.id) > 0
    };

    egui::Grid::new("buildings")
        .striped(true)
        .min_row_height(ROW_HEIGHT)
        .show(ui, |ui| {
            left_aligned(ui, NAME_WIDTH, |ui| {
                ui.strong("Building");
            });
            centered(ui, CELL_WIDTH, |ui| {
                ui.strong("Amount");
            });
            right_aligned(ui, ENERGY_WIDTH, |ui| {
                ui.strong("Energy / Minute");
            });
            right_aligned(ui, OUTPUT_WIDTH, |ui| {
                ui.strong("Production / Minute");
            });
            ui.end_row();

            for building in &buildings {
                if !has_row(draft, building) {
                    continue;
                }
                left_aligned(ui, NAME_WIDTH, |ui| {
                    draw_icon(ui, context, building);
                    ui.strong(building.line.name);
                });
                draw_amount(ui, context, draft, &plan, &building.id);
                right_aligned(ui, ENERGY_WIDTH, |ui| {
                    draw_energy(ui, context, building, &plan);
                });
                right_aligned(ui, OUTPUT_WIDTH, |ui| {
                    draw_output(ui, context, building, &plan);
                });
                let is_always_there = is_always_there(building.data);
                draw_undo(ui, context, draft, building.line, is_always_there);
                ui.end_row();
            }
        });

    ui.menu_button("+ Add Building", |ui| {
        egui::ScrollArea::vertical()
            .max_height(MISSING_HEIGHT)
            .min_scrolled_height(MISSING_HEIGHT)
            .show(ui, |ui| {
                draw_all_buildings(ui, context, draft, &plan, &buildings, has_row)
            });
    });
}

/// What it makes, including energy cells.
fn main_product(context: &PlanContext, building: &Building) -> Option<ItemId> {
    let recipe = building.data.kind.recipe()?;
    let recipe = context.context.game_data.item_recipes.get(recipe)?;
    recipe.output.first().map(|x| x.item_id)
}

fn draw_icon(ui: &mut Ui, context: &PlanContext, building: &Building) {
    let icons = &context.context.icons;
    let icon = match building.data.kind {
        PlanetBuildingKind::Defense { turrets } => icons.ship_modules.get(&turrets.weapon),
        PlanetBuildingKind::Storage { .. } => icons.pictures.get(&IconPicture::Storage),
        PlanetBuildingKind::Spaceport { .. } => icons.pictures.get(&IconPicture::DockingBay),
        _ => main_product(context, building).and_then(|x| icons.items.get(&x)),
    };
    match icon {
        Some(icon) => ui.add(*icon),
        // All names should start at the same position
        None => ui.allocate_response(egui::Vec2::splat(16.0), egui::Sense::hover()),
    };
}

fn draw_energy(ui: &mut Ui, context: &PlanContext, building: &Building, plan: &ModulePlan) {
    let rates = context.rates([(building.id, plan.amount(&building.id))]);
    let balance = rates.balance().into_iter();
    let energy = balance
        .filter(|(item, _)| *item == ENERGY_CELL_ITEM_ID)
        .map(|(_, amount)| amount)
        .sum::<f32>();
    if energy > 0.0 {
        ui.colored_label(INCREASE_COLOR, format!("+{}", format_number(energy)));
    } else if energy < 0.0 {
        ui.label(format!("−{}", format_number(-energy)));
    } else {
        ui.weak("-");
    }
}

/// What all of these buildings are able to do together, now and once everything is built.
fn draw_output(ui: &mut Ui, context: &PlanContext, building: &Building, plan: &ModulePlan) {
    let describe = |amount: u32| match building.data.kind {
        PlanetBuildingKind::Spaceport {
            ship_capacity,
            capacity,
            ..
        } => format!(
            "{} ships, {} space",
            ship_capacity * amount,
            format_number(capacity as f32 * amount as f32)
        ),
        PlanetBuildingKind::Storage { capacity } => {
            format!("{} space", format_number(capacity as f32 * amount as f32))
        }
        PlanetBuildingKind::Defense { turrets } => {
            let weapons = &context.context.game_data.ship_modules;
            let damage = turrets.damage_per_minute(weapons) * amount as f32;
            format!("{} damage", format_number(damage))
        }
        _ => {
            let product = main_product(context, building).filter(|x| *x != ENERGY_CELL_ITEM_ID);
            product.map_or("-".to_string(), |x| {
                format_number(context.rates([(building.id, amount)]).made(&x))
            })
        }
    };
    let (built, amount) = (plan.built(&building.id), plan.amount(&building.id));
    let (before, after) = (describe(built), describe(amount));
    match change_color(built as f32, amount as f32) {
        Some(color) if before != after => {
            // Both of them wouldn't fit if there's more than a single number
            let text = match building.data.kind {
                PlanetBuildingKind::Spaceport { .. } => after,
                _ => format!("{before} ➡ {after}"),
            };
            ui.label(RichText::new(text).color(color))
        }
        _ if after == "-" => ui.weak(after),
        _ => ui.label(after),
    };
}

/// Everything there is, except for spaceports and storage. All of them stay at the same position, no matter how many the
/// colony already has. Only adds an empty row, so nobody builds anything by accident.
/// Whatever doesn't work on this planet is also there, because players should get to know what others are good for.
fn draw_all_buildings(
    ui: &mut Ui,
    context: &PlanContext,
    draft: &mut Draft,
    plan: &ModulePlan,
    buildings: &[Building],
    has_row: impl Fn(&Draft, &Building) -> bool,
) {
    for category in PlanetBuildingCategory::ALL {
        let buildings = buildings
            .iter()
            .filter(|x| x.data.category == category && !is_infrastructure(x.data));
        let mut buildings: Vec<_> = buildings
            .map(|x| (x, check_more(context, &x.id, 0)))
            .collect();
        if buildings.is_empty() {
            continue;
        }
        buildings.sort_by_key(|(_, result)| result.is_err());

        let name = category.to_string();
        ui.strong(&name);
        egui::Grid::new(name).show(ui, |ui| {
            for (index, (building, result)) in buildings.into_iter().enumerate() {
                let has_row = has_row(draft, building);
                let reason = match result {
                    Err(reason) => Some(reason),
                    Ok(()) if plan.built(&building.id) > 0 => Some("Already built".to_string()),
                    Ok(()) if has_row => Some("Already in the table".to_string()),
                    Ok(()) => None,
                };
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        draw_icon(ui, context, building);
                        // Text would be centered without anything on the right side
                        let button = Button::new(building.line.name).right_text("");
                        let button = button.min_size(BUTTON_SIZE);
                        let button = ui.add_enabled(reason.is_none(), button);
                        let button = button.on_hover_ui(|ui| {
                            draw_costs(ui, context, plan, &building.id);
                        });
                        let button = if has_row {
                            button.on_disabled_hover_text(
                                "Use the + in the table above if you want more of them",
                            )
                        } else {
                            button
                        };
                        if button.clicked() {
                            draft.add_row(building.line);
                            ui.close();
                        }
                    });
                    if let Some(reason) = reason {
                        ui.horizontal(|ui| {
                            ui.add_space(REASON_INDENTATION);
                            ui.weak(reason);
                        });
                    }
                });
                if index % BUTTONS_PER_ROW == BUTTONS_PER_ROW - 1 {
                    ui.end_row();
                }
            }
        });
    }
}

/// What the next one of them costs, and how long that takes. Only on planets, because it depends on what's already there.
pub fn draw_costs(
    ui: &mut Ui,
    context: &PlanContext,
    plan: &ModulePlan,
    building: &ConstructableModuleId,
) {
    let costs = context.costs_after(plan.amounts().values().sum());
    let modules = &context.context.modules;
    let Some(data) = costs.and_then(|x| modules.get_with_costs(building, Some(x))) else {
        return;
    };
    for material in &data.required_materials {
        ui.horizontal(|ui| {
            if let Some(icon) = context.context.icons.items.get(&material.item_id) {
                ui.add(*icon);
            }
            let name = &context.context.game_data.items[material.item_id].name;
            ui.label(format!("{} x {name}", material.amount));
        });
    }
    let upgrades = &context.context.upgrades;
    let bonus = upgrades.bonus(context.sector, UpgradeEffect::PlanetBuildPower);
    let build_power = COLONY_BUILD_POWER * (100 + bonus) / 100;
    let seconds = data.required_build_power.div_ceil(build_power);
    ui.label(format!("Takes {}", format_duration(seconds)));
}

/// In minutes and seconds.
pub fn format_duration(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Whether the colony is able to run all of its buildings without buying any energy cells.
pub fn draw_energy_balance(ui: &mut Ui, context: &PlanContext, plan: &ModulePlan) {
    let rates = context.rates(plan.amounts());
    let (made, used) = (
        rates.made(&ENERGY_CELL_ITEM_ID),
        rates.used(&ENERGY_CELL_ITEM_ID),
    );
    let explain = |ui: &mut Ui| {
        ui.strong("Energy per Minute");
        ui.label(format!("Supply: {}", format_number(made)));
        ui.label(format!("Demand: {}", format_number(used)));
        if used > made {
            ui.label("The rest has to be delivered");
        }
    };
    let icon = context.context.icons.signs[&IconSign::Lightning];
    ui.add(icon.with_color(ENERGY_COLOR)).on_hover_ui(explain);
    let label = if used > made {
        let missing = format!("−{}", format_number(used - made));
        ui.colored_label(DECREASE_COLOR, missing)
    } else {
        ui.label(format!("+{}", format_number(made - used)))
    };
    label.on_hover_ui(explain);
}
