use crate::fleets::overview::FleetSummary;
use crate::fleets::{FleetOverview, FleetWindow};
use crate::scroll_area::{create_scroll_area, draw_visible_rows};
use crate::selection::details::DetailsContext;
use crate::selection::entity_list::draw_entity_list;
use crate::station_window::WARNING_COLOR;
use bevy::prelude::ResMut;
use bevy_egui::EguiContexts;
use bevy_egui::egui::{self, Align2, Button, CollapsingHeader, Ui, Vec2};
use common::constants::BevyResult;
use common::session_data::{Fleet, FleetId};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use player_input::Selection;
use std::collections::BTreeSet;

/// All others are only visible after scrolling.
const MAX_VISIBLE_ORDERS: f32 = 6.0;

/// Displays everything there is to know about the selected fleet. It's right where the details of everything else are.
pub fn draw_selected_fleet(
    mut egui: EguiContexts,
    mut window: ResMut<FleetWindow>,
    overview: FleetOverview,
    context: DetailsContext,
    mut selection: Selection,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    let Some(id) = selection.fleet() else {
        return Ok(());
    };
    let mut fleets = window.fleets(&player_commands, &context.fleets).into_iter();
    let Some((_, fleet)) = fleets.find(|(x, _)| *x == id) else {
        return Ok(());
    };
    let summaries = overview.summarize();
    let summary = summaries.of(id);

    egui::Window::new("Selected Fleet")
        .anchor(Align2::LEFT_CENTER, Vec2::ZERO)
        .title_bar(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            create_scroll_area(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading(&fleet.name);
                let mut send = |command| window.send(&mut player_commands, command);
                draw_orders(ui, &overview, id, &fleet, &mut send);
                draw_ships(
                    ui,
                    &context,
                    &fleet,
                    &summary,
                    summaries.supplying_shipyards,
                );
                draw_condition(ui, &summary);
                draw_supplies(ui, id, &fleet, &summary, &mut send);
                if !summary.ships.is_empty() {
                    CollapsingHeader::new("All Ships")
                        .id_salt(id)
                        .show(ui, |ui| {
                            draw_entity_list(ui, &context, summary.ships, &mut selection);
                        });
                }
                ui.separator();
                if ui.button("Edit Fleet").clicked() {
                    window.edit(id, &fleet);
                }
            });
        });
    Ok(())
}

fn draw_orders(
    ui: &mut Ui,
    overview: &FleetOverview,
    id: FleetId,
    fleet: &Fleet,
    send: &mut impl FnMut(PlayerCommand),
) {
    ui.horizontal(|ui| {
        ui.label(overview.describe_activity(fleet));
        if fleet.order().is_none() && !fleet.is_resupplying() {
            return;
        }
        let button = ui
            .small_button("Stop")
            .on_hover_text("The fleet forgets all of its orders, and stays where it is");
        if button.clicked() {
            send(PlayerCommand::StopFleet { fleet: id });
        }
    });
    // While everyone waits for repairs, even the first one still has to be done
    let is_busy = !fleet.is_resupplying();
    let next_orders: Vec<_> = fleet.orders().iter().skip(is_busy.into()).collect();
    if !next_orders.is_empty() {
        ui.label("After that:");
        let height = ui.spacing().interact_size.y;
        let amount = next_orders.len();
        egui::ScrollArea::vertical()
            .id_salt("orders")
            .max_height(MAX_VISIBLE_ORDERS * (height + ui.spacing().item_spacing.y))
            .show(ui, |ui| {
                draw_visible_rows(ui, amount, |ui, index| {
                    let queued = next_orders[index];
                    let button = ui.small_button("x");
                    if button.on_hover_text("Cancel this order").clicked() {
                        send(PlayerCommand::CancelFleetOrder {
                            fleet: id,
                            order: queued.id,
                        });
                    }
                    ui.label(format!(
                        "{}. {}",
                        index + 1,
                        overview.name_of_order(&queued.order)
                    ));
                });
            });
    }
    if fleet.orders().is_empty() {
        ui.weak("Right-click on the map to give one");
    }
}

fn draw_ships(
    ui: &mut Ui,
    context: &DetailsContext,
    fleet: &Fleet,
    summary: &FleetSummary,
    supplying_shipyards: u32,
) {
    ui.heading("Ships");
    let wanted_ships = fleet.wanted_ships();
    if summary.ships.is_empty() {
        ui.label("Nobody has joined yet");
    }
    let templates = context.ship_templates.get();
    let ids: BTreeSet<_> = (summary.templates.keys())
        .chain(wanted_ships.keys())
        .collect();
    for id in ids {
        let Some(template) = templates.get_latest(id) else {
            continue;
        };
        let present = summary.strength_of(*id).present;
        let amount = match wanted_ships.get(id) {
            _ if wanted_ships.is_empty() => format!("{present} x"),
            wanted => format!("{present} / {}", wanted.unwrap_or(&0)),
        };
        let spare = fleet.count_spare(*id, present);
        let design = &template.design;
        ui.horizontal(|ui| {
            ui.add(context.icons.ship_hulls[&design.hull]);
            ui.label(format!("{amount} {}", design.name));
            if spare > 0 {
                ui.weak(format!("({spare} spare)"))
                    .on_hover_text("They stay until another fleet needs them");
            }
        });
    }
    let missing = summary.count_missing(fleet);
    if missing > 0 {
        let reason = if !fleet.supplies.is_requesting_ships {
            ", but the fleet doesn't request any"
        } else if supplying_shipyards == 0 {
            ", but no shipyard supplies fleets"
        } else {
            ""
        };
        ui.colored_label(WARNING_COLOR, format!("{missing} missing{reason}"));
    }
    if summary.under_construction > 0 {
        ui.label(format!("{} under construction", summary.under_construction));
    }
    if summary.catching_up > 0 {
        ui.label(format!("{} on their way to the fleet", summary.catching_up));
    }
    if summary.retreating > 0 {
        ui.label(format!(
            "{} away for repairs or ammunition",
            summary.retreating
        ));
    }
}

fn draw_condition(ui: &mut Ui, summary: &FleetSummary) {
    let Some(hull) = summary.hull() else {
        return;
    };
    ui.heading("Condition");
    ui.label(format!("Hull: {hull} %"));
    if let Some(ammunition) = summary.ammunition() {
        ui.label(format!("Ammunition: {ammunition} %"));
    }
    if let Some(speed) = summary.slowest_speed {
        ui.label(format!("Speed: {speed:.0}u/s"))
            .on_hover_text("As fast as the slowest ship");
    }
}

fn draw_supplies(
    ui: &mut Ui,
    id: FleetId,
    fleet: &Fleet,
    summary: &FleetSummary,
    send: &mut impl FnMut(PlayerCommand),
) {
    ui.heading("Supplies");
    let needs_supplies = summary.needs_supplies() && !fleet.is_resupplying();
    let button = ui
        .add_enabled(needs_supplies, Button::new("Resupply and Repair All Ships"))
        .on_hover_text(
            "Everyone who's damaged or doesn't have all of their ammunition flies to the closest station that's able to help. The fleet waits for them, and continues with its orders after that",
        )
        .on_disabled_hover_text(match fleet.is_resupplying() {
            true => "They are already on their way",
            false => "Nobody needs anything",
        });
    if button.clicked() {
        send(PlayerCommand::ResupplyFleet { fleet: id });
    }
    let mut supplies = fleet.supplies;
    ui.checkbox(&mut supplies.is_requesting_ships, "Request missing ships")
        .on_hover_text("They fly to the fleet one by one. Turn this off if there's no safe way");
    ui.checkbox(&mut supplies.is_reloading, "Leave to reload ammunition")
        .on_hover_text("Turn this off if there's no safe way back to your stations");
    ui.horizontal(|ui| {
        let text = format!("Retreat below {} % hull", supplies.retreat_below);
        ui.checkbox(&mut supplies.is_retreating, text)
            .on_hover_text("Turn this off if there's no safe way back to your stations");
        for (text, changed) in [
            ("-", supplies.with_lower_limit()),
            ("+", supplies.with_higher_limit()),
        ] {
            let is_possible = supplies.is_retreating && changed != supplies;
            if ui
                .add_enabled(is_possible, Button::new(text).small())
                .clicked()
            {
                supplies = changed;
            }
        }
    });
    if supplies != fleet.supplies {
        send(PlayerCommand::ChangeFleetSupplies {
            fleet: id,
            supplies,
        });
    }
}
