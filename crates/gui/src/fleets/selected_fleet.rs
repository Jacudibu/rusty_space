use crate::fleets::overview::FleetSummary;
use crate::fleets::{FleetOverview, FleetWindow};
use crate::scroll_area::create_scroll_area;
use crate::selection::details::DetailsContext;
use crate::selection::entity_list::draw_entity_list;
use crate::station_window::WARNING_COLOR;
use bevy::prelude::ResMut;
use bevy_egui::EguiContexts;
use bevy_egui::egui::{self, Align2, CollapsingHeader, Ui, Vec2};
use common::constants::{BevyResult, RETREAT_BELOW_HULL_PERCENTAGE};
use common::session_data::{Fleet, FleetId};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use player_input::Selection;
use std::collections::BTreeSet;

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
                draw_order(ui, &overview, id, &fleet, &mut send);
                draw_ships(
                    ui,
                    &context,
                    &fleet,
                    &summary,
                    summaries.supplying_shipyards,
                );
                draw_condition(ui, &summary);
                draw_supplies(ui, id, &fleet, &mut send);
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

fn draw_order(
    ui: &mut Ui,
    overview: &FleetOverview,
    id: FleetId,
    fleet: &Fleet,
    send: &mut impl FnMut(PlayerCommand),
) {
    ui.horizontal(|ui| {
        ui.label(overview.describe_order(fleet));
        if fleet.order().is_none() {
            return;
        }
        let button = ui
            .small_button("Stop")
            .on_hover_text("The fleet stays where it is, and waits for orders");
        if button.clicked() {
            send(PlayerCommand::GiveFleetOrder {
                fleet: id,
                order: None,
            });
        }
    });
    if fleet.order().is_none() {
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

fn draw_supplies(ui: &mut Ui, id: FleetId, fleet: &Fleet, send: &mut impl FnMut(PlayerCommand)) {
    ui.heading("Supplies");
    let mut supplies = fleet.supplies;
    ui.checkbox(&mut supplies.is_requesting_ships, "Request missing ships")
        .on_hover_text("They fly to the fleet one by one. Turn this off if there's no safe way");
    ui.checkbox(&mut supplies.is_reloading, "Leave to reload ammunition")
        .on_hover_text("Turn this off if there's no safe way back to your stations");
    let text = format!("Retreat below {RETREAT_BELOW_HULL_PERCENTAGE} % hull");
    ui.checkbox(&mut supplies.is_retreating, text)
        .on_hover_text("Turn this off if there's no safe way back to your stations");
    if supplies != fleet.supplies {
        send(PlayerCommand::ChangeFleetSupplies {
            fleet: id,
            supplies,
        });
    }
}
