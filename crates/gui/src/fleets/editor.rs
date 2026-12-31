use crate::fleets::overview::{FleetSummaries, FleetSummary};
use crate::fleets::{FleetOverview, FleetWindow};
use crate::icon_editor::draw_ship_icon;
use crate::icons::{Icon, UiIcons};
use crate::ship_templates::ShipTemplates;
use crate::station_window::{
    FOOTER_BUTTON_SIZE, FOOTER_HEIGHT, MAX_PART_OF_SCREEN, WARNING_COLOR, draw_close_button,
    format_number,
};
use bevy::prelude::{Res, ResMut};
use bevy_egui::EguiContexts;
use bevy_egui::egui::{
    self, Align, Align2, Button, Color32, DragValue, Image, Layout, RichText, Sense, TextEdit, Ui,
};
use common::constants::BevyResult;
use common::session_data::{
    Fleet, FleetId, Fleets, ShipConfiguration, ShipConfigurationManifest, ShipTemplateId,
};
use common::types::persistent_entity_id::PersistentFactionId;
use game_data::{GunKind, ItemId, ItemManifest, ShipModuleId};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

const MAX_SIZE: egui::Vec2 = egui::vec2(880.0, 560.0);
const ROW_HEIGHT: f32 = 26.0;
const ICON_SIZE: f32 = 20.0;
const NAME_WIDTH: f32 = 190.0;
const STAT_WIDTH: f32 = 58.0;
/// Between the stats of a template and how many of them there are.
const GAP: f32 = 24.0;
const WANTED_WIDTH: f32 = 112.0;
const PRESENT_WIDTH: f32 = 64.0;
const STATE_WIDTH: f32 = 90.0;

/// Only limits what can be typed in.
const MAX_AMOUNT: u32 = 9999;
const MISSING_COLOR: Color32 = Color32::from_rgb(0x6f, 0xdc, 0x6f);

/// Nothing happens before the player is happy with their changes.
pub(super) struct FleetEditor {
    fleet: FleetId,
    name: String,
    /// Might contain zeros, otherwise these rows would disappear while somebody changes them.
    wanted: BTreeMap<ShipTemplateId, u32>,
    is_adding: bool,
    is_disbanding: bool,
}

impl FleetEditor {
    pub fn new(id: FleetId, fleet: &Fleet) -> Self {
        Self {
            fleet: id,
            name: fleet.name.clone(),
            wanted: fleet.wanted_ships().clone(),
            is_adding: fleet.wanted_ships().is_empty(),
            is_disbanding: false,
        }
    }

    /// Without one, everybody may stay.
    fn has_plan(&self) -> bool {
        self.wanted.values().any(|x| *x > 0)
    }

    fn new_name(&self, fleet: &Fleet) -> Option<String> {
        let name = self.name.trim();
        (name != fleet.name).then(|| name.to_string())
    }

    fn new_plan(&self, fleet: &Fleet) -> Option<BTreeMap<ShipTemplateId, u32>> {
        let mut plan = self.wanted.clone();
        plan.retain(|_, x| *x > 0);
        (plan != *fleet.wanted_ships()).then_some(plan)
    }
}

/// What matters most about a warship.
#[derive(Default, Copy, Clone)]
struct Stats {
    speed: f32,
    hull: f64,
    shield: f64,
    /// Per second. In the order of [DAMAGE].
    damage: [f64; 3],
}

const DAMAGE: [(GunKind, &str, ShipModuleId); 3] = [
    (
        GunKind::Kinetic,
        "Kinetic damage",
        ShipModuleId::from_name("kinetic_gun"),
    ),
    (
        GunKind::Beam,
        "Beam damage",
        ShipModuleId::from_name("beam"),
    ),
    (
        GunKind::Explosive,
        "Explosive damage",
        ShipModuleId::from_name("missile_launcher"),
    ),
];
const HULL: ShipModuleId = ShipModuleId::from_name("armor_plating");
const SHIELD: ShipModuleId = ShipModuleId::from_name("shield_generator");

impl Stats {
    fn of(ship: &ShipConfiguration) -> Self {
        let stats = &ship.computed_stats;
        let damage = DAMAGE.map(|(kind, ..)| {
            let guns = stats.guns.iter().filter(|x| x.kind == kind);
            guns.map(|x| f64::from(x.damage) * 1000.0 / x.cooldown as f64)
                .sum()
        });
        Self {
            speed: stats.engine.max_speed,
            hull: stats.hull_points.into(),
            shield: stats.shield.into(),
            damage,
        }
    }

    /// The fleet is as fast as its slowest ship.
    fn add(&mut self, other: &Self, amount: u32) {
        if amount == 0 {
            return;
        }
        let amount = f64::from(amount);
        self.speed = match self.speed {
            0.0 => other.speed,
            speed => speed.min(other.speed),
        };
        self.hull += other.hull * amount;
        self.shield += other.shield * amount;
        for (sum, damage) in self.damage.iter_mut().zip(other.damage) {
            *sum += damage * amount;
        }
    }

    fn columns(&self) -> [f64; 6] {
        let [kinetic, beam, explosive] = self.damage;
        [
            self.speed.round().into(),
            self.hull,
            self.shield,
            kinetic,
            beam,
            explosive,
        ]
    }
}

struct Context<'a> {
    icons: &'a UiIcons,
    items: &'a ItemManifest,
    templates: &'a ShipConfigurationManifest,
    faction: PersistentFactionId,
    fleet: &'a Fleet,
    summary: &'a FleetSummary,
    summaries: &'a FleetSummaries,
}

enum Decision {
    Close,
    Apply,
    Discard,
    Disband,
}

/// Lets the player decide which ships should be a part of a fleet.
#[allow(clippy::too_many_arguments)]
pub fn draw_editor(
    mut egui: EguiContexts,
    mut window: ResMut<FleetWindow>,
    overview: FleetOverview,
    templates: ShipTemplates,
    items: Res<ItemManifest>,
    icons: Res<UiIcons>,
    fleets: Res<Fleets>,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    let Some(mut editor) = window.editor.take() else {
        return Ok(());
    };
    let mut ours = window.fleets(&player_commands, &fleets).into_iter();
    let Some((id, fleet)) = ours.find(|(id, _)| *id == editor.fleet) else {
        return Ok(());
    };
    let summaries = overview.summarize();
    let context = Context {
        icons: &icons,
        items: &items,
        templates: templates.get(),
        faction: player_commands.faction(),
        fleet: &fleet,
        summary: &summaries.of(id),
        summaries: &summaries,
    };

    let egui = egui.ctx_mut()?;
    let size = (egui.content_rect().size() * MAX_PART_OF_SCREEN).min(MAX_SIZE);
    let decision = egui::Window::new("Edit Fleet")
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(size)
        .title_bar(false)
        .show(egui, |ui| draw_window(ui, &context, &mut editor));
    let decision = decision.and_then(|x| x.inner).flatten();

    match decision {
        Some(Decision::Close) => return Ok(()),
        Some(Decision::Discard) => editor = FleetEditor::new(id, &fleet),
        Some(Decision::Disband) => {
            window.send(
                &mut player_commands,
                PlayerCommand::DisbandFleet { fleet: id },
            );
            return Ok(());
        }
        Some(Decision::Apply) => {
            if let Some(name) = editor.new_name(&fleet) {
                let command = PlayerCommand::RenameFleet { fleet: id, name };
                window.send(&mut player_commands, command);
            }
            if let Some(ships) = editor.new_plan(&fleet) {
                let command = PlayerCommand::PlanFleet { fleet: id, ships };
                window.send(&mut player_commands, command);
            }
        }
        None => {}
    }
    window.editor = Some(editor);
    Ok(())
}

fn draw_window(ui: &mut Ui, context: &Context, editor: &mut FleetEditor) -> Option<Decision> {
    let mut decision = None;
    ui.horizontal(|ui| {
        ui.heading("Edit Fleet");
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if draw_close_button(ui) {
                decision = Some(Decision::Close);
            }
        });
    });
    ui.separator();
    let height = ui.available_height() - FOOTER_HEIGHT;
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                let name = TextEdit::singleline(&mut editor.name).hint_text(&context.fleet.name);
                ui.add(name.desired_width(f32::INFINITY));
            });
            draw_table(ui, context, editor);
            draw_missing_ships(ui, context, editor);
        });
    ui.separator();
    decision.or(draw_footer(ui, context, editor))
}

fn cell(ui: &mut Ui, width: f32, layout: Layout, add_contents: impl FnOnce(&mut Ui)) {
    let size = egui::vec2(width, ui.available_height());
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_size(size);
        add_contents(ui);
    });
}

fn number(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    cell(
        ui,
        width,
        Layout::right_to_left(Align::Center),
        add_contents,
    );
}

fn row(ui: &mut Ui, height: f32, add_contents: impl FnOnce(&mut Ui)) {
    let size = egui::vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(height);
        ui.spacing_mut().item_spacing.x = 4.0;
        add_contents(ui);
    });
}

fn draw_table(ui: &mut Ui, context: &Context, editor: &mut FleetEditor) {
    draw_header(ui, context);
    let templates = context.templates;
    let present = context.summary.templates.keys();
    let ids = editor.wanted.keys().chain(present).copied();
    let mut ships: Vec<_> = ids
        .filter_map(|id| Some((id, templates.get_latest(&id)?)))
        .collect();
    ships.sort_by_key(|(id, ship)| (&ship.design.name, *id));
    ships.dedup_by_key(|(id, _)| *id);

    let mut sum = Stats::default();
    for (id, ship) in &ships {
        let wanted = editor.wanted.get(id).copied().unwrap_or(0);
        let stats = Stats::of(ship);
        sum.add(&stats, wanted);
        ui.separator();
        ui.push_id(id, |ui| {
            row(ui, ROW_HEIGHT, |ui| {
                draw_ship(ui, context, ship);
                draw_stats(ui, &stats);
                let mut amount = wanted;
                draw_amount(ui, &mut amount);
                if amount != wanted {
                    editor.wanted.insert(*id, amount);
                }
                draw_state(ui, context.summary, *id, amount, editor.has_plan());
            });
        });
    }
    if !ships.is_empty() {
        ui.separator();
        row(ui, ROW_HEIGHT, |ui| {
            let left = Layout::left_to_right(Align::Center);
            cell(ui, NAME_WIDTH, left, |ui| {
                ui.strong("Whole fleet");
            });
            draw_stats(ui, &sum);
            let wanted: u64 = editor.wanted.values().map(|x| u64::from(*x)).sum();
            let center = Layout::centered_and_justified(egui::Direction::LeftToRight);
            cell(ui, WANTED_WIDTH, center, |ui| {
                ui.strong(format_number(wanted as f32));
            });
            number(ui, PRESENT_WIDTH, |ui| {
                ui.strong(format_number(context.summary.present() as f32));
            });
        });
    }

    let mut options = templates.available_to(context.faction);
    options.retain(|(id, x)| x.latest().is_armed() && !ships.iter().any(|(y, _)| y == id));
    if options.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let arrow = if editor.is_adding { "⏶" } else { "⏷" };
    let button = Button::new(format!("Add a ship template {arrow}"));
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    if ui.add_sized(size, button).clicked() {
        editor.is_adding = !editor.is_adding;
    }
    if !editor.is_adding {
        return;
    }
    for (id, template) in options {
        let ship = template.latest();
        ui.push_id(id, |ui| {
            row(ui, ROW_HEIGHT, |ui| {
                draw_ship(ui, context, ship);
                draw_stats(ui, &Stats::of(ship));
                let center = Layout::centered_and_justified(egui::Direction::LeftToRight);
                cell(ui, WANTED_WIDTH, center, |ui| {
                    if ui.button("Add").clicked() {
                        editor.wanted.insert(id, 1);
                    }
                });
            });
        });
    }
}

/// The icons don't need any text next to them, but not everybody knows them yet.
fn draw_header(ui: &mut Ui, context: &Context) {
    let icons = context.icons;
    let icon = |ui: &mut Ui, icon: Icon, name: &str| {
        number(ui, STAT_WIDTH, |ui| {
            let image = Image::from(icon).fit_to_exact_size(egui::Vec2::splat(ICON_SIZE));
            ui.add(image).on_hover_text(name);
        });
    };
    let height = 2.0 * ROW_HEIGHT;
    row(ui, height, |ui| {
        let left = Layout::left_to_right(Align::Center);
        cell(ui, NAME_WIDTH, left, |ui| {
            ui.weak("Ship template");
        });
        icon(ui, icons.speed, "Speed");
        icon(ui, icons.ship_modules[&HULL], "Hull points");
        icon(ui, icons.ship_modules[&SHIELD], "Shield");
        let spacing = ui.spacing().item_spacing.x;
        let width = 3.0 * STAT_WIDTH + 2.0 * spacing;
        cell(ui, width, Layout::top_down(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            row(ui, ROW_HEIGHT, |ui| {
                number(ui, width, |ui| {
                    ui.weak("Damage per second");
                });
            });
            row(ui, ROW_HEIGHT, |ui| {
                for (_, name, module) in DAMAGE {
                    icon(ui, icons.ship_modules[&module], name);
                }
            });
        });
        ui.add_space(GAP);
        let center = Layout::centered_and_justified(egui::Direction::LeftToRight);
        cell(ui, WANTED_WIDTH, center, |ui| {
            ui.weak("Wanted");
        });
        number(ui, PRESENT_WIDTH, |ui| {
            ui.weak("Present");
        });
    });
}

fn draw_ship(ui: &mut Ui, context: &Context, ship: &ShipConfiguration) {
    let template = context.templates.get_template(&ship.id.id);
    let is_available = template.is_some_and(|x| x.is_available_to(context.faction));
    let left = Layout::left_to_right(Align::Center);
    cell(ui, NAME_WIDTH, left, |ui| {
        let hull = context.icons.ship_hulls[&ship.design.hull];
        draw_ship_icon(ui, context.icons, hull, &ship.design.icon, ICON_SIZE);
        let name = RichText::new(&ship.design.name);
        if is_available && ship.is_armed() {
            ui.add(egui::Label::new(name).truncate());
        } else {
            ui.add(egui::Label::new(name.color(WARNING_COLOR)).truncate())
                .on_hover_text("Nobody builds these anymore");
        }
    });
}

fn draw_stats(ui: &mut Ui, stats: &Stats) {
    for value in stats.columns() {
        number(ui, STAT_WIDTH, |ui| {
            if value == 0.0 {
                ui.weak("-");
            } else {
                // Decimals would only make it harder to compare them
                let decimals = if value < 10.0 { 10.0 } else { 1.0 };
                let value = (value * decimals).round() / decimals;
                ui.label(format_number(value as f32));
            }
        });
    }
    ui.add_space(GAP);
}

fn draw_amount(ui: &mut Ui, amount: &mut u32) {
    let left = Layout::left_to_right(Align::Center);
    cell(ui, WANTED_WIDTH, left, |ui| {
        let size = egui::Vec2::splat(ROW_HEIGHT - 4.0);
        let is_wanted = *amount > 0;
        ui.add_enabled_ui(is_wanted, |ui| {
            if ui.add_sized(size, Button::new("-")).clicked() {
                *amount -= 1;
            }
        });
        let number = DragValue::new(amount).range(0..=MAX_AMOUNT).speed(0.1);
        ui.add_sized(egui::vec2(52.0, size.y), number);
        ui.add_enabled_ui(*amount < MAX_AMOUNT, |ui| {
            if ui.add_sized(size, Button::new("+")).clicked() {
                *amount += 1;
            }
        });
    });
}

fn draw_state(
    ui: &mut Ui,
    summary: &FleetSummary,
    id: ShipTemplateId,
    wanted: u32,
    has_plan: bool,
) {
    let strength = summary.strength_of(id);
    number(ui, PRESENT_WIDTH, |ui| {
        ui.label(format_number(strength.present as f32));
    });
    number(ui, STATE_WIDTH, |ui| {
        let missing = wanted.saturating_sub(strength.present);
        let spare = strength.present.saturating_sub(wanted);
        if missing > 0 {
            let label = ui.colored_label(MISSING_COLOR, format!("{missing} missing"));
            if strength.coming > 0 {
                label.on_hover_text(format!("{} of them on the way", strength.coming));
            }
        } else if spare > 0 && has_plan {
            ui.colored_label(WARNING_COLOR, format!("{spare} spare"));
        } else if has_plan {
            ui.weak("complete");
        }
    });
}

/// What it takes until everyone is there.
fn draw_missing_ships(ui: &mut Ui, context: &Context, editor: &FleetEditor) {
    let (mut missing, mut coming, mut available, mut spare) = (0, 0, 0, 0);
    let mut unbuilt = Vec::new();
    for (id, wanted) in &editor.wanted {
        let strength = context.summary.strength_of(*id);
        let lacking = wanted.saturating_sub(strength.present);
        let on_the_way = strength.coming.min(lacking);
        let left = lacking - on_the_way;
        let others = context.summaries.available_for(editor.fleet, *id).min(left);
        missing += lacking;
        coming += on_the_way;
        available += others;
        if let Some(amount) = NonZeroU32::new(left - others) {
            unbuilt.push((*id, amount));
        }
    }
    for (id, strength) in &context.summary.templates {
        let wanted = editor.wanted.get(id).copied().unwrap_or(0);
        if editor.has_plan() {
            spare += strength.present.saturating_sub(wanted);
        }
    }

    ui.add_space(8.0);
    if missing > 0 {
        ui.strong(match missing {
            1 => "1 missing ship".to_string(),
            x => format!("{} missing ships", format_number(x as f32)),
        });
        if context.fleet.supplies.is_requesting_ships {
            draw_sources(ui, context, coming, available);
        } else {
            let text = "This fleet doesn't request any ships right now.";
            ui.colored_label(WARNING_COLOR, text);
        }
        let materials = context.templates.required_materials(unbuilt);
        draw_materials(ui, context, materials);
    }
    if spare > 0 {
        ui.strong(match spare {
            1 => "1 spare ship".to_string(),
            x => format!("{} spare ships", format_number(x as f32)),
        });
        ui.label("Spare ships stay and fight with this fleet, until another fleet needs them.");
    }
}

fn draw_sources(ui: &mut Ui, context: &Context, coming: u32, available: u32) {
    let verb = |amount| if amount == 1 { "is" } else { "are" };
    if coming > 0 {
        let verb = verb(coming);
        ui.label(format!("{coming} {verb} on the way or under construction."));
    }
    if available > 0 {
        let verb = verb(available);
        ui.label(format!(
            "{available} {verb} in the reserve or spare elsewhere, and can join."
        ));
    }
    let FleetSummaries {
        shipyards,
        supplying_shipyards,
        ..
    } = context.summaries;
    if *supplying_shipyards == 0 {
        ui.colored_label(WARNING_COLOR, "No shipyard supplies fleets.");
    } else {
        ui.label(format!(
            "{supplying_shipyards} of {shipyards} shipyards build for fleets."
        ));
    }
}

fn draw_materials(ui: &mut Ui, context: &Context, materials: BTreeMap<ItemId, u32>) {
    let mut materials: Vec<_> = materials.into_iter().collect();
    materials.sort_by_key(|(id, _)| &context.items[*id].name);
    ui.horizontal_wrapped(|ui| {
        for (id, amount) in materials {
            // Otherwise, the icon and its text might end up in different lines
            let text = format!(
                "{} {}",
                format_number(amount as f32),
                context.items[id].name
            );
            let image = Image::from(context.icons.items[&id]);
            let image = image.fit_to_exact_size(egui::Vec2::splat(16.0));
            ui.add(
                Button::image_and_text(image, text)
                    .frame(false)
                    .sense(Sense::hover()),
            );
        }
    });
}

fn draw_footer(ui: &mut Ui, context: &Context, editor: &mut FleetEditor) -> Option<Decision> {
    let mut decision = None;
    let has_name = !editor.name.trim().is_empty();
    let is_changed =
        (editor.new_name(context.fleet)).is_some() || editor.new_plan(context.fleet).is_some();
    ui.horizontal(|ui| {
        let button = |text: RichText| Button::new(text).min_size(FOOTER_BUTTON_SIZE);
        let apply = button(RichText::new("Apply").strong());
        if ui.add_enabled(is_changed && has_name, apply).clicked() {
            decision = Some(Decision::Apply);
        }
        let discard = ui.add_enabled(is_changed, button("Discard".into()));
        if discard.clicked() {
            decision = Some(Decision::Discard);
        }
        if !has_name {
            ui.colored_label(WARNING_COLOR, "The fleet needs a name.");
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !editor.is_disbanding {
                let disband = ui
                    .add(button("Disband".into()))
                    .on_hover_text("Its ships stay where they are and wait for orders");
                editor.is_disbanding = disband.clicked();
                return;
            }
            // It's not at the same position, so a double click doesn't do any harm
            if ui.add(button("Keep it".into())).clicked() {
                editor.is_disbanding = false;
            }
            let text = RichText::new("Really disband?").color(WARNING_COLOR);
            if ui.add(button(text)).clicked() {
                decision = Some(Decision::Disband);
            }
        });
    });
    decision
}
