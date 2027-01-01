use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::entity_list::{draw_entity_list, draw_ordered_entity_list};
use crate::station_window::WARNING_COLOR;
use bevy::prelude::Entity;
use bevy_egui::egui::{self, Ui};
use common::components::production_facility::ProductionFacility;
use common::components::{ConstructionSiteStatus, DockingBay, Station, StationExtensions};
use common::constants;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::{BuyOrders, SellOrders, TradeOrder};
use game_data::Constructable;
use player_input::Selection;

pub fn draw_docking_bay(
    ui: &mut Ui,
    context: &DetailsContext,
    docking_bay: &DockingBay,
    selection: &mut Selection,
) {
    egui::CollapsingHeader::new(format!(
        "Docking Bay ({}/{})",
        docking_bay.docked().len(),
        docking_bay.capacity
    ))
    .default_open(true)
    .id_salt("docking_bay")
    .show(ui, |ui| {
        ui.label(format!(
            "{}/{} slots in use, {} waiting",
            docking_bay.inbound_ships().len() + docking_bay.outbound_ships().len(),
            docking_bay.simultaneous_inbound_and_outbound_capacity,
            docking_bay.dock_queue().count() + docking_bay.undock_queue().count(),
        ));
        let docked = docking_bay.docked().iter().map(Entity::from).collect();
        draw_entity_list(ui, context, docked, selection);

        // Undocking has a higher priority, so these are the next ones
        let [undocking, docking] = [
            docking_bay.undock_queue().map(Entity::from).collect(),
            docking_bay.dock_queue().map(Entity::from).collect(),
        ];
        draw_waiting_ships(ui, context, "Waiting to undock", undocking, selection);
        draw_waiting_ships(ui, context, "Waiting to dock", docking, selection);
    });
}

/// There might be a lot of them, and players also want to know what's below, so they have to expand it first.
fn draw_waiting_ships(
    ui: &mut Ui,
    context: &DetailsContext,
    title: &str,
    ships: Vec<Entity>,
    selection: &mut Selection,
) {
    if ships.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("{title} ({})", ships.len()))
        .id_salt(title)
        .show(ui, |ui| {
            draw_ordered_entity_list(ui, context, &ships, selection)
        });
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

pub fn draw_extensions(ui: &mut Ui, context: &DetailsContext, extensions: &StationExtensions) {
    if extensions.storage_modules.is_empty()
        && extensions.docking_modules.is_empty()
        && extensions.defense_modules.is_empty()
        && extensions.recycling_modules.is_empty()
        && extensions.buildings.is_empty()
    {
        return;
    }

    let modules = &context.constructable_modules;
    ui.heading("Extensions");
    for (amount, module) in extensions.installed_storage_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
    for (amount, building) in extensions.installed_buildings(modules) {
        ui.label(format!("  {amount}x {}", building.name));
    }
    for (amount, module) in extensions.installed_docking_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
    for (amount, module) in extensions.installed_defense_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
    for (amount, module) in extensions.installed_recycling_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
}

/// One line for every module that has something to do, and how many wrecks are next.
pub fn draw_recycling(ui: &mut Ui, context: &DetailsContext, station: StationEntity) {
    let Ok(position) = context.positions.get(station.into()) else {
        return;
    };
    let wrecks = context.wrecks.iter();
    let (attached, others): (Vec<_>, Vec<_>) =
        wrecks.partition(|(_, _, pulled_by)| pulled_by.is_some_and(|x| x.station == station));
    let range = constants::TRACTOR_BEAM_RANGE_OF_STATIONS;
    let waiting = others
        .iter()
        .filter(|(_, wreck, pulled_by)| pulled_by.is_none() && wreck.is_within(position, range));
    let waiting = waiting.count();
    if attached.is_empty() && waiting == 0 {
        return;
    }

    let now = context.simulation_time.now();
    ui.heading("Recycling");
    let mut attached = attached;
    attached.sort_by_key(|(wreck, ..)| wreck.id());
    for (wreck, position_of_wreck, pulled_by) in attached {
        let left: u32 = wreck.parts().values().sum();
        let is_close =
            position_of_wreck.is_within(position, constants::DISTANCE_TO_RECYCLED_WRECKS + 1.0);
        let status = match pulled_by.and_then(|x| x.step) {
            Some(step) if now.has_passed(step.finished_at) => "waiting for storage space".into(),
            Some(step) => {
                let seconds = now.remaining_time(step.finished_at).as_secs() + 1;
                format!("next ones in {seconds}")
            }
            None if is_close => "waiting for energy cells".into(),
            None => "being pulled in".into(),
        };
        ui.label(format!("    -> {left} parts left, {status}"));
    }
    if waiting > 0 {
        ui.label(format!("  Waiting wrecks: {waiting}"));
    }
}

pub fn draw_production(ui: &mut Ui, context: &DetailsContext, production: &ProductionFacility) {
    let game_data = &context.game_data;
    let now = context.simulation_time.now();

    ui.heading("Production");
    for (id, module) in &production.modules {
        let name = context.constructable_modules.name(&(*id).into());
        ui.label(format!("  {}x {name}", module.amount));
        for running in &module.running_recipes {
            let recipe = game_data.item_recipes.get(&running.recipe).unwrap();
            if now.has_passed(running.finished_at) {
                ui.label(format!(
                    "    -> {} is waiting for storage space",
                    recipe.name
                ));
            } else {
                ui.label(format!(
                    "    -> {} in {}",
                    recipe.name,
                    now.remaining_time(running.finished_at).as_secs() + 1
                ));
            }
        }
        for queued in &module.queued_recipes {
            let recipe = game_data.item_recipes.get(&queued.recipe).unwrap();
            ui.label(format!(
                "    {} (Queued{})",
                recipe.name,
                if queued.is_repeating { " [R]" } else { "" }
            ));
        }
    }
}

pub fn draw_construction_site(ui: &mut Ui, context: &DetailsContext, station: &Station) {
    let Some((construction_site, buy_orders, sell_orders)) = station
        .construction_site
        .and_then(|x| context.construction_sites.get(x.into()).ok())
    else {
        return;
    };
    let Some(constructable) = construction_site.current_job(&context.constructable_modules) else {
        return;
    };

    let required_build_power = constructable.required_build_power;
    let current_build = construction_site.current_build_progress();

    ui.horizontal(|ui| {
        ui.add(context.icons.construct);
        egui::CollapsingHeader::new(format!(
            "{} ({current_build:.0} / {required_build_power})",
            if construction_site.repairs.is_some() {
                "Repairs"
            } else {
                "Construction Site"
            }
        ))
        .default_open(true)
        .id_salt("construction_site")
        .show(ui, |ui| {
            match &construction_site.status {
                ConstructionSiteStatus::Ok => {}
                ConstructionSiteStatus::MissingMaterials(missing_materials) => {
                    ui.label("Missing ingredients:");
                    for x in missing_materials {
                        ui.label(format!(
                            "- {}",
                            context.game_data.items.get(x).unwrap().name
                        ));
                    }
                }
                ConstructionSiteStatus::MissingBuilders => {
                    ui.label("No builders!");
                }
                ConstructionSiteStatus::NoPower => {
                    ui.label("No power!");
                }
            }

            draw_orders(ui, context, buy_orders, sell_orders);
        });
    });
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
