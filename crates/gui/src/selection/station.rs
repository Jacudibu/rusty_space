use crate::build_order::{WARNING_COLOR, draw_build_order_editor, draw_expected_result};
use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::entity_list::{draw_entity_list, draw_ordered_entity_list};
use bevy::prelude::Entity;
use bevy_egui::egui::{self, Ui};
use common::components::production_facility::ProductionFacility;
use common::components::{ConstructionSiteStatus, DockingBay, Station, StationExtensions};
use economy::{BuyOrders, SellOrders, TradeOrder};
use game_data::Constructable;
use player_commands::{PlayerCommand, PlayerCommandWriter};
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
    if extensions.storage_modules.is_empty() && extensions.docking_modules.is_empty() {
        return;
    }

    let modules = &context.constructable_modules;
    ui.heading("Extensions");
    for (amount, module) in extensions.installed_storage_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
    for (amount, module) in extensions.installed_docking_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name_with_tier()));
    }
}

pub fn draw_production(ui: &mut Ui, context: &DetailsContext, production: &ProductionFacility) {
    let game_data = &context.game_data;
    let now = context.simulation_time.now();

    ui.heading("Production");
    for (id, module) in &production.modules {
        let definition = game_data.production_modules.get(id).unwrap();
        let name = definition.name_with_tier();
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
    let Some(constructable) = construction_site
        .build_order
        .first()
        .and_then(|x| context.constructable_modules.get(&x.module))
    else {
        return;
    };

    let required_build_power = constructable.required_build_power;
    let current_build = construction_site.current_build_progress;

    ui.horizontal(|ui| {
        ui.add(context.icons.construct);
        egui::CollapsingHeader::new(format!(
            "Construction Site ({current_build:.0} / {required_build_power})"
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

/// Displays the modules which are going to be added to the station, and lets the player change them.
pub fn draw_station_expansion(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    station: &Station,
    player_commands: &mut PlayerCommandWriter,
) {
    let modules = &context.constructable_modules;
    let construction_site = station
        .construction_site
        .and_then(|x| context.construction_sites.get(x.into()).ok())
        .map(|(construction_site, ..)| construction_site);
    let build_order = construction_site.map_or(&[][..], |x| &x.build_order);
    let modules_in_progress = construction_site.map_or(0, |x| x.modules_in_progress());

    let change = egui::CollapsingHeader::new("Expand Station")
        .id_salt("build_order")
        .show(ui, |ui| {
            let sector = item.position.map(|x| x.sector);
            let requirements = &context.module_requirements;
            let is_available = |module: &_| sector.is_some_and(|x| requirements.are_met(module, x));
            let change = draw_build_order_editor(
                ui,
                modules,
                is_available,
                build_order,
                modules_in_progress,
            );
            if !build_order.is_empty()
                && let Some(extensions) = item.extensions
            {
                let plan = context.stock_planner.create_plan(
                    item.production,
                    item.shipyard,
                    item.workforce,
                    build_order.iter().map(|x| x.module),
                );
                draw_expected_result(
                    ui,
                    &context.game_data.items,
                    modules,
                    &plan,
                    extensions,
                    build_order,
                );
            }
            change
        })
        .body_returned
        .flatten();

    if let Some(change) = change {
        player_commands.send(PlayerCommand::ChangeBuildOrder {
            station: station.id,
            change,
        });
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
