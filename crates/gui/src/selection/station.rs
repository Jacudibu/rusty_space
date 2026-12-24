use crate::build_order::{draw_build_order_editor, draw_expected_result};
use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{self, Ui};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{ConstructionSiteStatus, DockingBay, Station, StationExtensions};
use economy::{BuyOrders, SellOrders, TradeOrder};
use player_commands::{PlayerCommand, PlayerCommandWriter};

pub fn draw_docking_bay(ui: &mut Ui, context: &DetailsContext, docking_bay: &DockingBay) {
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
        for x in docking_bay.docked().iter() {
            ui.label(context.name_of(x));
        }
    });
}

pub fn draw_extensions(ui: &mut Ui, context: &DetailsContext, extensions: &StationExtensions) {
    if extensions.storage_modules.is_empty() && extensions.docking_modules.is_empty() {
        return;
    }

    let modules = &context.constructable_modules;
    ui.heading("Extensions");
    for (amount, module) in extensions.installed_storage_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name));
    }
    for (amount, module) in extensions.installed_docking_modules(modules) {
        ui.label(format!("  {amount}x {}", module.name));
    }
}

pub fn draw_production(ui: &mut Ui, context: &DetailsContext, production: &ProductionFacility) {
    let game_data = &context.game_data;
    let now = context.simulation_time.now();

    ui.heading("Production");
    for (id, module) in &production.modules {
        let definition = game_data.production_modules.get_by_ref(id).unwrap();
        ui.label(format!("  {}x {}", module.amount, definition.name));
        for running in &module.running_recipes {
            let recipe = game_data.item_recipes.get_by_ref(&running.recipe).unwrap();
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
            let recipe = game_data.item_recipes.get_by_ref(&queued.recipe).unwrap();
            ui.label(format!(
                "    {} (Queued{})",
                recipe.name,
                if queued.is_repeating { " [R]" } else { "" }
            ));
        }
    }
}

pub fn draw_shipyard(ui: &mut Ui, context: &DetailsContext, shipyard: &Shipyard) {
    let now = context.simulation_time.now();

    ui.heading("Ship Construction");
    for (id, module) in &shipyard.modules {
        let definition = context.game_data.shipyard_modules.get_by_ref(id).unwrap();
        ui.label(format!("{}x {}", module.amount, definition.name));

        for order in &module.active {
            let definition = context
                .session_data
                .ship_configurations
                .get_by_id(&order.ship_config)
                .unwrap();

            ui.label(format!(
                "  - {} | {}",
                definition.name,
                now.remaining_time(order.finished_at).as_secs() + 1
            ));
        }
    }
    if !shipyard.queue.is_empty() {
        ui.label(format!("Queue: {} Ships", shipyard.queue.len()));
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
        .and_then(|x| context.constructable_modules.get(x))
    else {
        return;
    };

    let required_build_power = constructable.required_build_power;
    let current_build = construction_site.current_build_progress;

    ui.horizontal(|ui| {
        ui.image(context.icons.construct);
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
                            context.game_data.items.get_by_ref(x).unwrap().name
                        ));
                    }
                }
                ConstructionSiteStatus::MissingBuilders => {
                    ui.label("No builders!");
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
            let change = draw_build_order_editor(ui, modules, build_order, modules_in_progress);
            if !build_order.is_empty()
                && let Some(extensions) = item.extensions
            {
                draw_expected_result(
                    ui,
                    &context.stock_planner,
                    modules,
                    item.production,
                    item.shipyard,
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
                items.get_by_ref(item_id).unwrap().name,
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
                items.get_by_ref(item_id).unwrap().name,
                data.price
            ));
        }
    }
}
