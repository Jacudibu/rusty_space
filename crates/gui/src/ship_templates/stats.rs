use crate::icons::Icon;
use crate::ship_templates::ship_view::GUN_KINDS;
use crate::ship_templates::{DesignContext, ShipTemplateWindow};
use crate::station_window::format_number;
use bevy_egui::egui::{self, Color32, Grid, Response, ScrollArea, Ui};
use common::session_data::ship_configs::{ShipConfigurationComputedStats, ShipDesign};
use game_data::{GunKind, ItemId, ShipModuleEffect, ShipModuleId, ShipSlot};
use std::collections::BTreeMap;

const BETTER_COLOR: Color32 = Color32::from_rgb(0x6f, 0xdc, 0x6f);
const WORSE_COLOR: Color32 = Color32::from_rgb(0xff, 0x8a, 0x7a);
/// All tables are below each other, so their columns should start at the same position.
const NAME_WIDTH: f32 = 130.0;
/// Everything larger than this doesn't need any decimals.
const LARGE_NUMBER: f32 = 20.0;

/// Everything the guns of a ship are capable of.
#[derive(Default)]
pub struct Guns {
    damage_per_second: BTreeMap<GunKind, f32>,
    ammunition_per_second: f32,
    longest_range: u32,
}

impl Guns {
    pub fn of(
        context: &DesignContext,
        slots: &[ShipSlot],
        modules: &[Option<ShipModuleId>],
    ) -> Self {
        let mut result = Self::default();
        for (slot, module) in slots.iter().zip(modules) {
            let module = module.and_then(|x| context.game_data.ship_modules.get(&x));
            if let Some(module) = module.and_then(|x| x.version_for(slot))
                && let ShipModuleEffect::Gun {
                    kind,
                    damage,
                    range,
                    cooldown,
                    ammunition,
                } = module.effect
            {
                let shots_per_second = 1000.0 / cooldown as f32;
                *result.damage_per_second.entry(kind).or_default() +=
                    damage as f32 * shots_per_second;
                result.ammunition_per_second += ammunition as f32 * shots_per_second;
                result.longest_range = result.longest_range.max(range);
            }
        }
        result
    }

    pub fn describe_ammunition(&self, amount: u32) -> String {
        if self.ammunition_per_second == 0.0 {
            return "Not needed".to_string();
        }
        match amount as f32 / self.ammunition_per_second {
            0.0 => String::new(),
            seconds if seconds < 60.0 => format!("Lasts for {seconds:.0} seconds"),
            seconds => format!("Lasts for {:.0} minutes", seconds / 60.0),
        }
    }
}

/// Something that isn't impossible, but most likely a mistake.
pub fn find_problem(
    context: &DesignContext,
    design: &ShipDesign,
    stats: &ShipConfigurationComputedStats,
) -> Option<&'static str> {
    let slots = &context.game_data.ship_hulls[design.hull].slots;
    let guns = Guns::of(context, slots, &design.modules);
    if guns.ammunition_per_second > 0.0 && design.ammunition == 0 {
        Some("This ship needs ammunition, but has none on board.")
    } else if stats.asteroid_mining_amount.is_some() && stats.cargo_space.ore == 0 {
        Some("Without an ore bay, this ship has to return all the time.")
    } else if stats.gas_harvesting_amount.is_some() && stats.cargo_space.gas == 0 {
        Some("Without a gas tank, this ship has to return all the time.")
    } else {
        None
    }
}

struct Stat {
    name: &'static str,
    value: f32,
    unit: &'static str,
    /// The only thing that shouldn't be too high is the weight.
    is_better_if_lower: bool,
}

/// Always contains the same ones in the same order, so nothing moves while players compare modules.
fn list_stats(
    context: &DesignContext,
    design: &ShipDesign,
    stats: &ShipConfigurationComputedStats,
) -> Vec<(&'static str, Vec<Stat>)> {
    let stat = |name, value, unit| Stat {
        name,
        value,
        unit,
        is_better_if_lower: false,
    };
    let slots = &context.game_data.ship_hulls[design.hull].slots;
    let guns = Guns::of(context, slots, &design.modules);
    let damage = |kind| guns.damage_per_second.get(&kind).copied();
    let [beam, kinetic, explosive] = GUN_KINDS.map(|x| damage(x).unwrap_or_default());
    let or_none = |x: Option<u32>| x.unwrap_or_default() as f32;
    let engine = &stats.engine;
    vec![
        (
            "Fighting",
            vec![
                stat("Beam Damage", beam, "/s"),
                stat("Kinetic Damage", kinetic, "/s"),
                stat("Explosive Damage", explosive, "/s"),
                stat("Longest Range", guns.longest_range as f32, ""),
                stat("Shield", stats.shield as f32, ""),
                stat("Hull Points", stats.hull_points as f32, ""),
            ],
        ),
        (
            "Flying",
            vec![
                stat("Speed", engine.max_speed, ""),
                stat("Acceleration", engine.acceleration, ""),
                stat("Turning", engine.max_angular_speed.to_degrees(), "°/s"),
                Stat {
                    is_better_if_lower: true,
                    ..stat("Weight", stats.weight as f32, "")
                },
            ],
        ),
        (
            "Working",
            vec![
                stat("Cargo", stats.cargo_space.everything as f32, ""),
                stat("Ore Only", stats.cargo_space.ore as f32, ""),
                stat("Gas Only", stats.cargo_space.gas as f32, ""),
                stat("Mining", or_none(stats.asteroid_mining_amount), "/s"),
                stat("Gas Harvesting", or_none(stats.gas_harvesting_amount), "/s"),
                stat("Build Power", or_none(stats.build_power), ""),
            ],
        ),
    ]
}

/// What the ship is capable of, and what it takes to build it. While the mouse is above a module, it shows what that one
/// would change.
pub fn draw(ui: &mut Ui, context: &DesignContext, window: &ShipTemplateWindow) {
    let mut drafts = window.drafts.iter();
    let Some(draft) = drafts.find(|x| Some(x.id) == window.selected) else {
        return;
    };
    let current = draft.design(context);
    let mut next = current.clone();
    if let Some(choice) = window.hovered {
        next.modules = draft.modules_with(context, window.slot, choice);
    }
    let (Ok(stats), Ok(next_stats)) = (context.stats_of(&current), context.stats_of(&next)) else {
        return;
    };

    ScrollArea::vertical()
        .id_salt("stats")
        .auto_shrink(false)
        .show(ui, |ui| {
            let before = list_stats(context, &current, &stats);
            let after = list_stats(context, &next, &next_stats);
            for ((title, before), (_, after)) in before.into_iter().zip(after) {
                ui.weak(title);
                Grid::new(title).num_columns(3).show(ui, |ui| {
                    for (before, after) in before.iter().zip(&after) {
                        draw_stat(ui, before, after);
                        ui.end_row();
                    }
                });
            }
            draw_materials(ui, context, &stats, &next_stats);
        });
}

/// Players would wonder about changes that aren't even visible.
fn round(number: f32) -> f32 {
    if number >= LARGE_NUMBER {
        number.round()
    } else {
        (number * 10.0).round() / 10.0
    }
}

fn draw_stat(ui: &mut Ui, before: &Stat, after: &Stat) {
    let value = round(after.value);
    let change = round(after.value) - round(before.value);
    if value == 0.0 && change == 0.0 {
        draw_name(ui, |ui| ui.weak(after.name));
        ui.weak("-");
        return;
    }
    draw_name(ui, |ui| ui.label(after.name));
    ui.strong(format!("{}{}", format_number(value), after.unit));
    draw_change(ui, change, after.is_better_if_lower);
}

fn draw_name(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> Response) {
    ui.horizontal(|ui| {
        ui.set_min_width(NAME_WIDTH);
        add_contents(ui)
    });
}

fn draw_change(ui: &mut Ui, change: f32, is_better_if_lower: bool) {
    // Differences between large numbers aren't precise enough to find out whether they are the same
    if change.abs() < 0.05 {
        return;
    }
    let color = if (change > 0.0) == is_better_if_lower {
        WORSE_COLOR
    } else {
        BETTER_COLOR
    };
    let sign = if change > 0.0 { "+" } else { "-" };
    ui.colored_label(color, format!("{sign}{}", format_number(change.abs())));
}

fn draw_materials(
    ui: &mut Ui,
    context: &DesignContext,
    before: &ShipConfigurationComputedStats,
    after: &ShipConfigurationComputedStats,
) {
    let mut amounts = BTreeMap::<ItemId, [u32; 2]>::new();
    for (index, stats) in [before, after].into_iter().enumerate() {
        for material in &stats.required_materials {
            amounts.entry(material.item_id).or_default()[index] = material.amount;
        }
    }
    let items = &context.game_data.items;
    let mut amounts: Vec<_> = amounts.into_iter().collect();
    amounts.sort_by_key(|(id, _)| &items[*id].name);

    ui.weak("Materials");
    Grid::new("materials").num_columns(3).show(ui, |ui| {
        for (id, [before, after]) in amounts {
            ui.horizontal(|ui| {
                ui.set_min_width(NAME_WIDTH);
                let icon: Icon = context.icons.items[&id];
                ui.add(egui::Image::from(icon).fit_to_exact_size(egui::Vec2::splat(16.0)));
                ui.label(&items[id].name);
            });
            ui.strong(format_number(after as f32));
            draw_change(ui, after as f32 - before as f32, true);
            ui.end_row();
        }
    });
}
