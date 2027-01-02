use crate::selection::details::{
    ConstructionSiteComponentsItem, DetailsContext, SelectableComponentsItem,
};
use crate::selection::entity_list::{draw_entity_list, draw_ordered_entity_list};
use crate::selection::goods::draw_goods_table;
use crate::selection::widgets::{STORAGE_COLOR, Value, draw_bar, draw_labeled_value, shorten};
use crate::station_window::WARNING_COLOR;
use bevy::prelude::Entity;
use bevy_egui::egui::{self, Align, Layout, Response, Ui};
use common::components::production_facility::{ProductionFacility, ProductionModule};
use common::components::{ConstructionSiteStatus, DockingBay, Station, Sunlight, Wreck};
use common::constants;
use common::simulation_time::CurrentSimulationTimestamp;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::{BuyOrders, SellOrders, TradeOrder};
use game_data::{
    Constructable, ConstructableModuleId, ProducerId, RecipeData, RecipeElement, RecipeId,
    UpgradeEffect,
};
use player_input::Selection;
use std::collections::BTreeSet;

pub fn describe_docking_bay(docking_bay: &DockingBay) -> Value {
    let waiting = docking_bay.dock_queue().count() + docking_bay.undock_queue().count();
    let waiting = match waiting {
        0 => String::new(),
        waiting => format!(", {waiting} waiting"),
    };
    Value::normal(format!(
        "{} / {}{waiting}",
        shorten(docking_bay.docked().len() as u32),
        shorten(docking_bay.capacity),
    ))
}

/// Which of the lists are expanded.
pub struct DockingBayView {
    queue: bool,
    moving: bool,
    docked: bool,
}

impl Default for DockingBayView {
    fn default() -> Self {
        Self {
            queue: false,
            moving: false,
            docked: true,
        }
    }
}

pub fn draw_docking_bay(
    ui: &mut Ui,
    context: &DetailsContext,
    docking_bay: &DockingBay,
    view: &mut DockingBayView,
    selection: &mut Selection,
) {
    // Undocking has a higher priority, so these are the next ones
    let undocking: Vec<_> = docking_bay.undock_queue().map(Entity::from).collect();
    let docking: Vec<_> = docking_bay.dock_queue().map(Entity::from).collect();
    let title = match undocking.len() + docking.len() {
        0 => "Queue (Empty)".to_string(),
        waiting => format!("Queue ({waiting})"),
    };
    draw_expandable_list(ui, "queue", &title, &mut view.queue, |ui| {
        if undocking.is_empty() && docking.is_empty() {
            ui.label("Nobody is waiting");
        }
        for (title, ships) in [("Undocking", undocking), ("Docking", docking)] {
            if !ships.is_empty() {
                ui.label(format!("{title} ({})", ships.len()));
                ui.push_id(title, |ui| {
                    draw_ordered_entity_list(ui, context, &ships, selection)
                });
            }
        }
    });

    let inbound = docking_bay.inbound_ships().iter();
    let moving = inbound.chain(docking_bay.outbound_ships());
    let moving: Vec<_> = moving.map(Entity::from).collect();
    let limit = docking_bay.slots();
    let title = format!(
        "Docking or undocking right now ({} / {limit})",
        moving.len()
    );
    draw_expandable_list(ui, "moving", &title, &mut view.moving, |ui| {
        if moving.is_empty() {
            ui.label("Nobody is on the move");
        }
        draw_entity_list(ui, context, moving, selection);
    })
    .on_hover_text(format!(
        "Only {limit} ships can dock or undock at the same time.\nAll others have to wait in the queue."
    ));

    let docked: Vec<_> = docking_bay.docked().iter().map(Entity::from).collect();
    let title = format!("Docked ({} / {})", docked.len(), docking_bay.capacity);
    draw_expandable_list(ui, "docked", &title, &mut view.docked, |ui| {
        if docked.is_empty() {
            ui.label("Nobody is docked");
        }
        draw_entity_list(ui, context, docked, selection);
    });
}

/// There might be a lot of ships, and players also want to know what's below.
///
/// # Returns
/// The title.
fn draw_expandable_list(
    ui: &mut Ui,
    id: &str,
    title: &str,
    is_open: &mut bool,
    draw_content: impl FnOnce(&mut Ui),
) -> Response {
    let header = egui::CollapsingHeader::new(title)
        .id_salt(id)
        .open(Some(*is_open))
        .show(ui, draw_content)
        .header_response;
    if header.clicked() {
        *is_open = !*is_open;
    }
    header
}

/// Nobody should have to wonder why a station doesn't do anything.
pub fn draw_power(ui: &mut Ui, context: &DetailsContext, item: &SelectableComponentsItem) {
    if !context.ownership.has_power(item.entity.into()) {
        ui.colored_label(
            WARNING_COLOR,
            "No power: The generator of this sector is dormant",
        );
    }
}

/// How many of them there are, and their name. Starts with those that do something on their own.
pub fn installed_modules(
    context: &DetailsContext,
    item: &SelectableComponentsItem,
) -> Vec<(u32, String)> {
    let modules = &context.constructable_modules;
    let production = item.production.iter().flat_map(|x| &x.modules);
    let production = production.map(|(id, x)| (x.amount, modules.name(&(*id).into())));
    let shipyards = item.shipyard.iter().flat_map(|x| &x.modules);
    let shipyards = shipyards.map(|(id, x)| {
        let id = ConstructableModuleId::ShipyardModule(*id);
        (x.amount, modules.name(&id))
    });
    let mut result: Vec<_> = production.chain(shipyards).collect();

    if let Some(extensions) = item.extensions {
        let recycling = extensions.installed_recycling_modules(modules);
        result.extend(recycling.map(|(amount, x)| (amount, x.name_with_tier())));
        let storage = extensions.installed_storage_modules(modules);
        result.extend(storage.map(|(amount, x)| (amount, x.name_with_tier())));
        let buildings = extensions.installed_buildings(modules);
        result.extend(buildings.map(|(amount, x)| (amount, x.name.clone())));
        let docking = extensions.installed_docking_modules(modules);
        result.extend(docking.map(|(amount, x)| (amount, x.name_with_tier())));
        let defense = extensions.installed_defense_modules(modules);
        result.extend(defense.map(|(amount, x)| (amount, x.name_with_tier())));
    }
    result
}

/// Wrecks next to a station.
pub struct Recycling<'a> {
    /// There's a module for each of them, and a line that tells what it's doing.
    attached: Vec<(&'a Wreck, String)>,
    /// Nobody has time for these right now.
    waiting: usize,
}

impl<'a> Recycling<'a> {
    pub fn at(context: &'a DetailsContext, station: StationEntity) -> Self {
        let mut result = Self {
            attached: Vec::new(),
            waiting: 0,
        };
        let Ok(position) = context.positions.get(station.into()) else {
            return result;
        };
        let now = context.simulation_time.now();
        for (wreck, position_of_wreck, pulled_by) in &context.wrecks {
            let Some(pulled_by) = pulled_by else {
                if position_of_wreck.is_within(position, constants::TRACTOR_BEAM_RANGE_OF_STATIONS)
                {
                    result.waiting += 1;
                }
                continue;
            };
            if pulled_by.station != station {
                continue;
            }
            let is_close =
                position_of_wreck.is_within(position, constants::DISTANCE_TO_RECYCLED_WRECKS + 1.0);
            let status = match pulled_by.step {
                Some(step) if now.has_passed(step.finished_at) => {
                    "waiting for storage space".to_string()
                }
                Some(step) => {
                    let seconds = now.remaining_time(step.finished_at).as_secs() + 1;
                    format!("next ones in {seconds}")
                }
                None if is_close => "waiting for energy cells".to_string(),
                None => "being pulled in".to_string(),
            };
            result.attached.push((wreck, status));
        }
        result.attached.sort_by_key(|(wreck, _)| wreck.id());
        result
    }

    pub fn describe(&self) -> Value {
        match self.attached.len() + self.waiting {
            0 => Value::weak("idle"),
            1 => Value::normal("1 wreck"),
            wrecks => Value::normal(format!("{wrecks} wrecks")),
        }
    }

    /// One line for every module that has something to do, and how many wrecks are next.
    pub fn draw(&self, ui: &mut Ui) {
        if self.attached.is_empty() && self.waiting == 0 {
            ui.label("There aren't any wrecks close to this station");
        }
        for (wreck, status) in &self.attached {
            let left: u32 = wreck.parts().values().sum();
            ui.label(format!("{left} parts left, {status}"));
        }
        if self.waiting > 0 {
            ui.label(format!("Waiting wrecks: {}", self.waiting));
        }
    }
}

/// The finished ones are still waiting for storage space, so their module isn't doing anything.
fn count_active(module: &ProductionModule, now: CurrentSimulationTimestamp) -> u32 {
    let running = module.running_recipes.iter();
    running
        .filter(|x| now.has_not_passed(x.finished_at))
        .count() as u32
}

pub fn describe_production(context: &DetailsContext, production: &ProductionFacility) -> Value {
    let now = context.simulation_time.now();
    let modules = production.modules.values();
    let total: u32 = modules.clone().map(|x| x.amount).sum();
    let active: u32 = modules.map(|x| count_active(x, now)).sum();
    let text = format!("{} of {} running", shorten(active), shorten(total));
    match active < total {
        true => Value::warning(text),
        false => Value::normal(text),
    }
}

/// What the modules make out of something else, when the next one is done, and why some of them have to wait.
pub fn draw_production(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    production: &ProductionFacility,
) {
    for (id, module) in &production.modules {
        let recipes = module.queued_recipes.iter().map(|x| x.recipe);
        let recipes: BTreeSet<_> = recipes
            .chain(module.running_recipes.iter().map(|x| x.recipe))
            .collect();
        let name = context.constructable_modules.name(&(*id).into());
        for recipe in recipes {
            let Some(data) = context.game_data.item_recipes.get(&recipe) else {
                continue;
            };
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(format!("{}x {name}", module.amount));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    draw_recipe(ui, context, data)
                });
            });
            draw_runs(ui, context, item, (id, module), (recipe, data));
        }
    }
}

/// Everything is drawn from right to left.
fn draw_recipe(ui: &mut Ui, context: &DetailsContext, recipe: &RecipeData) {
    let draw_elements = |ui: &mut Ui, elements: &[RecipeElement]| {
        for element in elements.iter().rev() {
            let name = &context.game_data.items[element.item_id].name;
            (ui.add(context.icons.items[&element.item_id])).on_hover_text(name);
            ui.label(element.amount.to_string());
        }
    };
    draw_elements(ui, &recipe.output);
    if !recipe.input.is_empty() {
        ui.label("➡");
        draw_elements(ui, &recipe.input);
    }
}

fn draw_runs(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    (producer, module): (&ProducerId, &ProductionModule),
    (id, recipe): (RecipeId, &RecipeData),
) {
    let now = context.simulation_time.now();
    let runs = module.running_recipes.iter();
    let runs = runs.filter(|x| x.recipe == id);
    let (finished, active): (Vec<_>, Vec<_>) = runs.partition(|x| now.has_passed(x.finished_at));
    let next = active.iter().map(|x| now.remaining_time(x.finished_at));
    let progress = next.clone().min().map_or(0.0, |remaining| {
        // Happiness might have changed since it was started, but it's always close enough
        let duration = (item.workforce).map_or(recipe.duration, |x| x.speed_up(recipe.duration));
        let speed = (context.workforce_demand.producers).speed_of(producer, item.conditions.get());
        let duration = Sunlight::duration_at(speed, duration);
        let bonus = item.position.map_or(0, |x| {
            (context.sector_upgrades).bonus(x.sector, UpgradeEffect::ProductionSpeed)
        });
        let duration = Sunlight::duration_at(100 + bonus, duration).max(1);
        1.0 - remaining.as_millis() as f32 / duration as f32
    });
    draw_bar(ui, progress, STORAGE_COLOR);
    if let Some(next) = next.min() {
        let seconds = next.as_secs() + 1;
        ui.label(format!("{} running, next in {seconds}", active.len()));
    }
    if !finished.is_empty() {
        let text = format!("{} waiting for storage space", finished.len());
        ui.colored_label(WARNING_COLOR, text);
    }

    let idle = (module.amount as usize).saturating_sub(module.running_recipes.len());
    if idle == 0 {
        return;
    }
    let missing = recipe.input.iter().filter(|x| {
        let inventory = item.inventory;
        inventory.is_none_or(|inventory| inventory.available_right_now(&x.item_id) < x.amount)
    });
    let missing = missing.map(|x| context.game_data.items[x.item_id].name.as_str());
    let missing = missing.collect::<Vec<_>>().join(", ");
    let text = match missing.is_empty() {
        true => format!("{idle} idle"),
        false => format!("{idle} idle, missing: {missing}"),
    };
    ui.colored_label(WARNING_COLOR, text);
}

/// What's being built at a station right now.
pub struct Construction<'a> {
    components: ConstructionSiteComponentsItem<'a, 'a>,
    required_build_power: u32,
}

impl<'a> Construction<'a> {
    /// None if there's nothing to do.
    pub fn at(context: &'a DetailsContext, station: &Station) -> Option<Self> {
        let site = station.construction_site?;
        let components = context.construction_sites.get(site.into()).ok()?;
        let job = components
            .site
            .current_job(&context.constructable_modules)?;
        Some(Self {
            components,
            required_build_power: job.required_build_power,
        })
    }

    fn progress(&self) -> f32 {
        self.components.site.current_build_progress() / self.required_build_power.max(1) as f32
    }

    pub fn describe(&self) -> Value {
        let text = format!("{:.0} %", (self.progress() * 100.0).floor());
        match self.components.site.status {
            ConstructionSiteStatus::Ok => Value::normal(text),
            _ => Value::warning(text),
        }
    }

    pub fn draw(&self, ui: &mut Ui, context: &DetailsContext) {
        let site = self.components.site;
        let modules = &context.constructable_modules;
        let mut build_order = site.build_order.iter();
        let name = match &site.repairs {
            Some(_) => "Repairs".to_string(),
            None => build_order
                .next()
                .map_or(String::new(), |x| modules.name(&x.module)),
        };
        let progress = site.current_build_progress();
        let progress = format!("{progress:.0} / {}", self.required_build_power);
        draw_labeled_value(ui, &name, &Value::normal(progress));
        draw_bar(ui, self.progress(), STORAGE_COLOR);
        match build_order.len() {
            0 => {}
            1 => drop(ui.label("There's 1 more module in the queue")),
            amount => drop(ui.label(format!("There are {amount} more modules in the queue"))),
        }

        match &site.status {
            ConstructionSiteStatus::Ok => {}
            ConstructionSiteStatus::MissingMaterials(missing) => {
                let items = &context.game_data.items;
                let missing: Vec<_> = missing.iter().map(|x| items[*x].name.as_str()).collect();
                let text = format!("Missing: {}", missing.join(", "));
                ui.colored_label(WARNING_COLOR, text);
            }
            ConstructionSiteStatus::MissingBuilders => {
                ui.colored_label(WARNING_COLOR, "No builders!");
            }
            ConstructionSiteStatus::NoPower => {
                ui.colored_label(WARNING_COLOR, "No power!");
            }
        }
        let components = &self.components;
        if let Some(inventory) = components.inventory {
            let (buys, sells) = (components.buy_orders, components.sell_orders);
            ui.add_space(6.0);
            draw_goods_table(ui, context, inventory, buys, sells);
        }
    }
}

pub fn draw_orders(
    ui: &mut Ui,
    context: &DetailsContext,
    buy_orders: Option<&BuyOrders>,
    sell_orders: Option<&SellOrders>,
) {
    let items = &context.game_data.items;

    if let Some(buy_orders) = buy_orders.filter(|x| !x.is_empty()) {
        ui.heading("Buy Orders");
        for (item_id, data) in buy_orders.orders() {
            ui.label(format!(
                "Buying {}x{} for {}C",
                data.amount,
                items.get(item_id).unwrap().name,
                data.price
            ));
        }
    }

    if let Some(sell_orders) = sell_orders.filter(|x| !x.is_empty()) {
        ui.heading("Sell Orders");
        for (item_id, data) in sell_orders.orders() {
            ui.label(format!(
                "Selling {}x{} for {}C",
                data.amount,
                items.get(item_id).unwrap().name,
                data.price
            ));
        }
    }
}
