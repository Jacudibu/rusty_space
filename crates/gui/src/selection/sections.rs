//! Ships, stations and colonies have two columns. The left one is an overview, and decides what's inside the other one.

use crate::icon_editor::draw_ship_icon;
use crate::selection::details::{
    DetailsContext, OtherWindows, SelectableComponentsItem, draw_celestial, draw_interaction_queue,
    sector_of,
};
use crate::selection::station::{self, Construction, DockingBayView, Recycling};
use crate::selection::widgets::{
    HULL_COLOR, SHIELD_COLOR, STORAGE_COLOR, Value, draw_bar, draw_labeled_value,
    draw_section_button, draw_title, shorten,
};
use crate::selection::{assigned_ships, colony, goods, role, shipyard, tasks, workforce};
use crate::ship_stats::draw_ship_stats;
use crate::station_window::WARNING_COLOR;
use bevy::prelude::Entity;
use bevy_egui::egui::{self, Align, Align2, Context, Label, Layout, RichText, ScrollArea, Ui};
use common::components::SelectableEntity;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentShipId, PersistentStationId,
};
use common::types::trade_assignment::SuppliedBuilding;
use economy::Inventory;
use player_commands::{PlayerCommand, PlayerCommandWriter};
use player_input::Selection;

const ICON_SIZE: f32 = 24.0;
/// Scroll bars and a bit of empty space.
const COLUMN_DISTANCE: f32 = 12.0;

/// Everything that fits into the right column. There's only space for one of them.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Section {
    Goods,
    DockingBay,
    AssignedShips,
    ShipConstruction,
    Production,
    Recycling,
    Construction,
    Modules,
    Tasks,
    Cargo,
    Stats,
}

impl Section {
    const fn name(self, is_on_planet: bool) -> &'static str {
        match self {
            Self::Goods => "Goods",
            Self::DockingBay => "Docking Bay",
            Self::AssignedShips => assigned_ships::TITLE,
            Self::ShipConstruction => "Ship Construction",
            Self::Production => "Production",
            Self::Recycling => "Recycling",
            Self::Construction => "Construction",
            Self::Modules if is_on_planet => "Buildings",
            Self::Modules => "Modules",
            Self::Tasks => "Tasks",
            Self::Cargo => "Cargo",
            Self::Stats => "Stats",
        }
    }
}

/// What the player wants to see. That's forgotten as soon as something else gets selected.
#[derive(Default)]
pub struct View {
    /// None until the player picks something. The first section usually is the most interesting one.
    picked: Option<Section>,
    /// What we've been drawing before.
    last: Option<Section>,
    shows_workforce: bool,
    docking_bay: DockingBayView,
    /// Tasks come and go, and their buttons shouldn't move away from the mouse every time.
    /// So it only ever gets wider, until the player opens another section.
    ship_section_width: Option<(Section, f32)>,
}

/// How much space there is for the columns. Only the height changes if it isn't enough.
struct WindowSize {
    left: f32,
    right: f32,
    min_height: f32,
}

const STATION_SIZE: WindowSize = WindowSize {
    left: 270.0,
    right: 440.0,
    min_height: 480.0,
};
/// The right column usually is smaller than that, see [ship_section_width].
const SHIP_SIZE: WindowSize = WindowSize {
    left: 270.0,
    right: 360.0,
    min_height: 320.0,
};

/// The planet is only there for colonies.
#[allow(clippy::too_many_arguments)]
pub fn draw_window<'a, 'w, 's>(
    egui: &Context,
    context: &DetailsContext,
    item: &'a SelectableComponentsItem<'w, 's>,
    planet: Option<&'a SelectableComponentsItem<'w, 's>>,
    view: &mut View,
    selection: &mut Selection,
    player_commands: &mut PlayerCommandWriter,
    windows: &mut OtherWindows,
) {
    const HEADER_HEIGHT: f32 = 50.0;
    const BORDER: f32 = 10.0;
    /// There's a bar with buttons.
    const SPACE_AT_BOTTOM: f32 = 70.0;
    let size = match item.ship {
        Some(_) => WindowSize {
            right: ship_section_width(egui, context, item, view),
            ..SHIP_SIZE
        },
        None => STATION_SIZE,
    };
    let screen = egui.content_rect();
    // It only grows towards the bottom, so everything stays at the same place while the player clicks through the sections
    let top = (screen.height() - size.min_height - HEADER_HEIGHT) / 2.0;
    let top = top.max(BORDER);
    egui::Window::new("Selection Sections")
        .anchor(Align2::LEFT_TOP, egui::vec2(0.0, top))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui, |ui| {
            ui.set_width(size.left + size.right + 2.0 * COLUMN_DISTANCE);
            let selected = planet.unwrap_or(item);
            draw_header(ui, context, selected, item, player_commands, windows);
            ui.separator();

            let available = screen.bottom() - ui.cursor().top() - SPACE_AT_BOTTOM;
            let min_height = size.min_height.min(available);
            let is_new = view.last.is_none();
            let create_scroll_area = |salt, is_new| {
                let scroll_area = ScrollArea::vertical()
                    .id_salt(salt)
                    .max_height(available)
                    .min_scrolled_height(available)
                    .auto_shrink([false, true]);
                // Otherwise, it would continue wherever the player has scrolled to before
                match is_new {
                    true => scroll_area.vertical_scroll_offset(0.0),
                    false => scroll_area,
                }
            };
            let columns = ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let scroll_area = create_scroll_area("overview", is_new);
                draw_column(ui, size.left, min_height, scroll_area, |ui| {
                    draw_overview(
                        ui,
                        context,
                        item,
                        planet,
                        view,
                        selection,
                        player_commands,
                        windows,
                    );
                });
                let Some(section) = current_section(context, item, view) else {
                    return;
                };
                let is_new = view.last.replace(section) != Some(section);
                let scroll_area = create_scroll_area("section", is_new);
                draw_column(ui, size.right, min_height, scroll_area, |ui| {
                    ui.push_id(section.name(false), |ui| {
                        draw_section(
                            ui,
                            context,
                            section,
                            item,
                            view,
                            selection,
                            player_commands,
                            windows,
                        );
                    });
                });
            });
            let columns = columns.response.rect;
            let x = columns.left() + size.left + COLUMN_DISTANCE / 2.0;
            let line = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter().vline(x, columns.y_range(), line);
        });
}

/// The height only depends on what's inside if there's a lot of it. The scroll bar is next to the content.
fn draw_column(
    ui: &mut Ui,
    width: f32,
    min_height: f32,
    scroll_area: ScrollArea,
    draw_content: impl FnOnce(&mut Ui),
) {
    let size = egui::vec2(width + COLUMN_DISTANCE, min_height);
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = ui.ctx().global_style().spacing.item_spacing;
        scroll_area.show(ui, |ui| {
            ui.set_width(width);
            ui.set_min_height(min_height);
            draw_content(ui);
        });
    });
}

/// There's no need to hide half of the map behind an empty window.
fn ship_section_width(
    egui: &Context,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    view: &mut View,
) -> f32 {
    const MIN_WIDTH: f32 = 200.0;
    let Some(section) = current_section(context, item, view) else {
        return MIN_WIDTH;
    };
    let needed = match (section, item.task_queue) {
        (Section::Cargo, _) => goods::CARGO_WIDTH,
        (Section::Tasks, Some(tasks)) => tasks::width_of_tasks(egui, context, tasks),
        _ => 270.0,
    };
    let before = view.ship_section_width.filter(|(x, _)| *x == section);
    let before = before.map_or(MIN_WIDTH, |(_, width)| width);
    let width = needed.clamp(before, SHIP_SIZE.right);
    view.ship_section_width = Some((section, width));
    width
}

fn current_section(
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    view: &View,
) -> Option<Section> {
    let available = available_sections(context, item);
    let picked = view.picked.filter(|x| available.contains(x));
    picked.or(available.first().copied())
}

/// The first one is visible until the player picks something else.
fn available_sections(context: &DetailsContext, item: &SelectableComponentsItem) -> Vec<Section> {
    let has_inventory = item.inventory.is_some();
    let sections = if item.ship.is_some() {
        vec![
            (Section::Tasks, item.task_queue.is_some()),
            (Section::Cargo, has_inventory),
            (Section::Stats, true),
        ]
    } else {
        let is_building =
            (item.station).is_some_and(|station| Construction::at(context, station).is_some());
        let has_recycling = (item.extensions).is_some_and(|x| !x.recycling_modules.is_empty());
        let has_production = item.production.is_some_and(|x| !x.modules.is_empty());
        let has_modules = !station::installed_modules(context, item).is_empty();
        vec![
            (Section::Goods, has_inventory),
            (Section::DockingBay, item.docking_bay.is_some()),
            (
                Section::ShipConstruction,
                item.shipyard.is_some() && has_inventory,
            ),
            (Section::Production, has_production),
            (Section::Recycling, has_recycling),
            (Section::Construction, is_building),
            (Section::Modules, has_modules),
            // Always there, but new stations should start with something more interesting
            (Section::AssignedShips, item.station.is_some()),
        ]
    };
    let available = sections.into_iter().filter(|(_, exists)| *exists);
    available.map(|(section, _)| section).collect()
}

fn our_ship(
    item: &SelectableComponentsItem,
    player_commands: &PlayerCommandWriter,
) -> Option<PersistentShipId> {
    let is_ours = item.owner.is_some_and(|x| player_commands.owns(x));
    item.ship.filter(|_| is_ours).map(|x| x.id())
}

fn our_station(
    item: &SelectableComponentsItem,
    player_commands: &PlayerCommandWriter,
) -> Option<PersistentStationId> {
    let is_ours = item.owner.is_some_and(|x| player_commands.owns(x));
    item.station.filter(|_| is_ours).map(|x| x.id)
}

/// Tells what it is, and where. All the buttons in here are about the entire thing.
fn draw_header(
    ui: &mut Ui,
    context: &DetailsContext,
    selected: &SelectableComponentsItem,
    item: &SelectableComponentsItem,
    player_commands: &mut PlayerCommandWriter,
    windows: &mut OtherWindows,
) {
    ui.horizontal(|ui| {
        let Ok(summary) = context.summaries.get(selected.entity) else {
            return;
        };
        draw_icon(ui, context, summary.selectable);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(ship) = our_ship(item, player_commands) {
                draw_self_destruct_button(ui, ship, player_commands);
            }
            // There's nothing to decide about a colony before it has a spaceport
            let is_new_colony =
                item.on_planet && item.extensions.is_none_or(|x| !x.has_spaceport());
            if let Some(station) = our_station(item, player_commands).filter(|_| !is_new_colony) {
                let is_open = windows.station.is_open(station);
                let text = match item.on_planet {
                    true => "Change Buildings",
                    false => "Change Modules",
                };
                let icon = egui::Image::from(context.icons.repair);
                let icon = icon.fit_to_exact_size(egui::vec2(20.0, 20.0));
                let button = egui::Button::image_and_text(icon, RichText::new(text).size(16.0))
                    .image_tint_follows_text_color(true)
                    .min_size(egui::vec2(0.0, 32.0))
                    .selected(is_open);
                if ui.add(button).clicked() {
                    windows.station.toggle(station);
                }
            }

            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let name = RichText::new(summary.name.as_str()).heading();
                ui.add(Label::new(name).truncate())
                    .on_hover_text(summary.entity.to_string());
                let place = sector_of(context, selected);
                let place = place.map(|x| format!("In sector {x}"));
                let sunlight = selected.sunlight.map(|x| format!("{x} sunlight"));
                let speed = (summary.ship_velocity).map(|x| format!("{:.0} u/s", x.forward));
                let text: Vec<_> = [place, sunlight, speed].into_iter().flatten().collect();
                let text = RichText::new(text.join(", "));
                ui.add(Label::new(text).truncate());
            });
        });
    });
}

fn draw_icon(ui: &mut Ui, context: &DetailsContext, selectable: &SelectableEntity) {
    let templates = context.ship_templates.get();
    let icon = context.icons.get_selectable(selectable, templates);
    match selectable {
        SelectableEntity::Ship(id) if let Some(configuration) = templates.get_by_id(id) => {
            let ship_icon = &configuration.design.icon;
            draw_ship_icon(ui, &context.icons, icon, ship_icon, ICON_SIZE);
        }
        _ => {
            let size = egui::Vec2::splat(ICON_SIZE);
            ui.add(egui::Image::from(icon).fit_to_exact_size(size));
        }
    }
}

/// The left column. Everything that's important enough to be always visible, and a button for each section.
#[allow(clippy::too_many_arguments)]
fn draw_overview<'a, 'w, 's>(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &'a SelectableComponentsItem<'w, 's>,
    planet: Option<&'a SelectableComponentsItem<'w, 's>>,
    view: &mut View,
    selection: &mut Selection,
    player_commands: &mut PlayerCommandWriter,
    windows: &mut OtherWindows,
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    if planet.is_some() {
        colony::draw_owner(ui, context, item);
    }
    if item.station.is_some() {
        station::draw_power(ui, context, item);
    }
    draw_health(ui, context, item);

    let available = available_sections(context, item);
    let current = current_section(context, item, view);
    let mut picked = None;
    let mut draw_button = |ui: &mut Ui, section: Section, value: &Value| {
        if draw_section_button(
            ui,
            section.name(item.on_planet),
            value,
            current == Some(section),
        )
        .clicked()
        {
            picked = Some(section);
        }
    };
    if let Some(ship) = item.ship {
        if let Some(inventory) = item.inventory {
            draw_button(ui, Section::Cargo, &describe_storage(inventory));
            draw_bar(ui, inventory.ratio(), STORAGE_COLOR);
        }
        ui.add_space(4.0);
        let our_ship = our_ship(item, player_commands);
        let picker = &mut windows.building_picker;
        role::draw_role(ui, context, item, our_ship, player_commands, picker);
        if let Some(fleet) = item.role.fleet()
            && our_ship.is_some()
            && ui.button("Select Fleet").clicked()
        {
            selection.replace_with_fleet(fleet);
        }
        ui.add_space(4.0);
        if let Some(task_queue) = item.task_queue {
            let value = match task_queue.iter().count() {
                0 => Value::weak("idle"),
                tasks => Value::normal(tasks.to_string()),
            };
            draw_button(ui, Section::Tasks, &value);
        }
        let configuration = context.ship_templates.get().get_by_id(&ship.config_id());
        let template = configuration.map_or(String::new(), |x| {
            format!("{} (v{})", x.design.name, x.id.version)
        });
        draw_button(ui, Section::Stats, &Value::weak(template));
    } else {
        if let Some(inventory) = item.inventory {
            draw_button(ui, Section::Goods, &describe_storage(inventory));
            draw_bar(ui, inventory.ratio(), STORAGE_COLOR);
        }
        if let Some(docking_bay) = item.docking_bay {
            let value = station::describe_docking_bay(docking_bay);
            draw_button(ui, Section::DockingBay, &value);
        } else if !item.on_planet {
            ui.label("No Docking Bay");
        }
        if let Some(station) = item.station {
            let ships = (context.ship_assignments).of(SuppliedBuilding::Station(station.id));
            draw_button(ui, Section::AssignedShips, &ships.describe());
        }
        let our_station = our_station(item, player_commands);
        if let Some(workforce) = item.workforce {
            workforce::draw_workforce(
                ui,
                context,
                item,
                workforce,
                our_station,
                &mut view.shows_workforce,
                player_commands,
            );
        }
        if let (Some(shipyard), Some(inventory)) = (item.shipyard, item.inventory) {
            let value = shipyard::describe_shipyard(ui, context, shipyard, inventory, our_station);
            draw_button(ui, Section::ShipConstruction, &value);
            if let Some(station) = our_station
                && shipyard::draw_new_order(ui, context, shipyard, station, player_commands)
            {
                view.picked = Some(Section::ShipConstruction);
            }
        }
        if let Some(production) = item.production.filter(|x| !x.modules.is_empty()) {
            let value = station::describe_production(context, production);
            draw_button(ui, Section::Production, &value);
        }
        if available.contains(&Section::Recycling) {
            let value = Recycling::at(context, item.entity.into()).describe();
            draw_button(ui, Section::Recycling, &value);
        }
        if let Some(station) = item.station
            && let Some(construction) = Construction::at(context, station)
        {
            draw_button(ui, Section::Construction, &construction.describe());
        }
        let modules = station::installed_modules(context, item);
        let modules: u32 = modules.iter().map(|(amount, _)| amount).sum();
        if modules > 0 {
            draw_button(ui, Section::Modules, &Value::normal(shorten(modules)));
        }
    }
    if picked.is_some() {
        view.picked = picked;
    }

    if let Some(planet) = planet {
        ui.add_space(4.0);
        draw_celestial(ui, context, planet);
    }
    let queue = planet.unwrap_or(item).interaction_queue;
    if let Some(queue) = queue {
        draw_interaction_queue(ui, context, queue, selection);
    }
}

fn describe_storage(inventory: &Inventory) -> Value {
    Value::normal(format!(
        "{} / {}",
        shorten(inventory.total_used_space()),
        shorten(inventory.capacity())
    ))
}

fn draw_health(ui: &mut Ui, context: &DetailsContext, item: &SelectableComponentsItem) {
    let Some(health) = item.health else {
        return;
    };
    let mut draw = |label, current: u32, max: u32, color| {
        let text = format!("{} / {}", shorten(current), shorten(max));
        draw_labeled_value(ui, label, &Value::normal(text));
        draw_bar(ui, current as f32 / max.max(1) as f32, color);
    };
    draw("Hull", health.hull(), health.max_hull(), HULL_COLOR);
    if health.max_shield() > 0 {
        let shield = health.shield(context.simulation_time.now());
        draw("Shield", shield, health.max_shield(), SHIELD_COLOR);
    }
    if item.is_retreating {
        let is_warship = item.guns && !item.role.is_working();
        let text = if is_warship { "Retreating" } else { "Fleeing" };
        ui.colored_label(WARNING_COLOR, text);
    }
}

/// The right column.
#[allow(clippy::too_many_arguments)]
fn draw_section(
    ui: &mut Ui,
    context: &DetailsContext,
    section: Section,
    item: &SelectableComponentsItem,
    view: &mut View,
    selection: &mut Selection,
    player_commands: &mut PlayerCommandWriter,
    windows: &mut OtherWindows,
) {
    let our_ship = our_ship(item, player_commands);
    let our_station = our_station(item, player_commands);
    draw_title(ui, section.name(item.on_planet), |ui| {
        if section == Section::Cargo
            && let (Some(ship), Some(inventory)) = (our_ship, item.inventory)
        {
            draw_drop_button(ui, context, item.entity, ship, inventory, player_commands);
        }
        if section == Section::ShipConstruction
            && our_station.is_some()
            && ui.button("Design Ships (T)").clicked()
        {
            windows.ship_templates.is_open = true;
        }
    });
    ui.add_space(4.0);

    match section {
        Section::Goods => goods::draw_goods(ui, context, item),
        Section::DockingBay => {
            if let Some(docking_bay) = item.docking_bay {
                let view = &mut view.docking_bay;
                station::draw_docking_bay(ui, context, docking_bay, view, selection);
            }
        }
        Section::AssignedShips => {
            if let Some(station) = item.station {
                let ships = (context.ship_assignments).of(SuppliedBuilding::Station(station.id));
                ships.draw(ui, context, selection);
            }
        }
        Section::ShipConstruction => {
            if let (Some(shipyard), Some(inventory)) = (item.shipyard, item.inventory) {
                shipyard::draw_shipyard(
                    ui,
                    context,
                    shipyard,
                    inventory,
                    our_station,
                    player_commands,
                );
            }
        }
        Section::Production => {
            if let Some(production) = item.production {
                station::draw_production(ui, context, item, production);
            }
        }
        Section::Recycling => Recycling::at(context, item.entity.into()).draw(ui),
        Section::Construction => {
            let construction = item.station.and_then(|x| Construction::at(context, x));
            if let Some(construction) = construction {
                construction.draw(ui, context);
            }
        }
        Section::Modules => {
            for (amount, name) in station::installed_modules(context, item) {
                ui.label(format!("{amount}x {name}"));
            }
        }
        Section::Tasks => {
            if let Some(task_queue) = item.task_queue {
                tasks::draw_tasks(ui, context, task_queue, our_ship, player_commands);
            }
        }
        Section::Cargo => {
            if let Some(inventory) = item.inventory {
                goods::draw_cargo(ui, context, inventory);
            }
        }
        Section::Stats => {
            let templates = context.ship_templates.get();
            let configuration = item.ship.and_then(|x| templates.get_by_id(&x.config_id()));
            if let Some(configuration) = configuration {
                draw_ship_stats(ui, &configuration.computed_stats);
            }
        }
    }
}

/// Unlike with the menu for right clicks, there's no need to choose anything. It's gone right away.
fn draw_drop_button(
    ui: &mut Ui,
    context: &DetailsContext,
    entity: Entity,
    ship: PersistentShipId,
    inventory: &Inventory,
    player_commands: &mut PlayerCommandWriter,
) {
    let has_cargo = inventory.inventory().values().any(|x| x.current > 0);
    let has_space = context.able_to_jettison.contains(entity);
    let icon = context.icons.cargo_crate;
    let button = egui::Button::image_and_text(icon, "Drop All Cargo");
    let response = ui
        .add_enabled(has_cargo && has_space, button)
        .on_hover_text("Leaves everything behind right here, and cancels all tasks")
        .on_disabled_hover_text(match has_cargo {
            true => "Not possible inside a station or a gate",
            false => "There's nothing on board",
        });
    if response.clicked() {
        player_commands.send(PlayerCommand::JettisonCargo { ship });
    }
}

fn draw_self_destruct_button(
    ui: &mut Ui,
    ship: PersistentShipId,
    player_commands: &mut PlayerCommandWriter,
) {
    // The button is inside a menu, so nobody will press it by accident.
    ui.menu_button("Self-Destruct", |ui| {
        if ui.button("Destroy this ship").clicked() {
            player_commands.send(PlayerCommand::DestroyShip { ship });
        }
    });
}
