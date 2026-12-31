use crate::fleets::overview::FleetSummary;
use crate::fleets::{FleetOverview, FleetWindow};
use crate::scroll_area::create_scroll_area;
use crate::selection::details::DetailsContext;
use crate::selection::entity_list::draw_entity_list;
use crate::station_window::draw_name;
use bevy::prelude::ResMut;
use bevy_egui::EguiContexts;
use bevy_egui::egui::{self, Align2, CollapsingHeader, Ui, Vec2};
use common::constants::{BevyResult, RETREAT_BELOW_HULL_PERCENTAGE};
use common::session_data::{Fleet, FleetId};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use player_input::Selection;

/// Displays everything there is to know about the selected fleet. It's right where the details of everything else are.
pub fn draw_selected_fleet(
    mut egui: EguiContexts,
    mut window: ResMut<FleetWindow>,
    overview: FleetOverview,
    context: DetailsContext,
    mut selection: Selection,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    send_name(&mut window, &selection, &mut player_commands);
    let Some(id) = selection.fleet() else {
        return Ok(());
    };
    let mut fleets = window.fleets(&player_commands, &context.fleets).into_iter();
    let Some((_, fleet)) = fleets.find(|(x, _)| *x == id) else {
        return Ok(());
    };
    let (mut summaries, _) = overview.summarize();
    let summary = summaries.remove(&id).unwrap_or_default();

    egui::Window::new("Selected Fleet")
        .anchor(Align2::LEFT_CENTER, Vec2::ZERO)
        .title_bar(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            create_scroll_area(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut new_name = window.new_name.take().map(|(_, name)| name);
                let is_done = draw_name(ui, &fleet.name, &mut new_name);
                window.new_name = new_name.map(|x| (id, x));
                if is_done {
                    rename(&mut window, &mut player_commands);
                }

                let mut send = |command| window.send(&mut player_commands, command);
                draw_order(ui, &overview, id, &fleet, &mut send);
                draw_ships(ui, &context, &summary);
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
                // The button is inside a menu, so nobody will press it by accident.
                ui.menu_button("Disband", |ui| {
                    let button = ui
                        .button("Disband this fleet")
                        .on_hover_text("Its ships stay where they are and wait for orders");
                    if button.clicked() {
                        send(PlayerCommand::DisbandFleet { fleet: id });
                    }
                });
            });
        });
    Ok(())
}

/// The text field is gone as soon as the player clicks on something else, but that shouldn't undo anything.
fn send_name(
    window: &mut ResMut<FleetWindow>,
    selection: &Selection,
    player_commands: &mut PlayerCommandWriter,
) {
    let is_different = |(id, _): &(FleetId, _)| selection.fleet() != Some(*id);
    if window.new_name.as_ref().is_some_and(is_different) {
        rename(window, player_commands);
    }
}

fn rename(window: &mut FleetWindow, player_commands: &mut PlayerCommandWriter) {
    if let Some((fleet, name)) = window.new_name.take()
        && !name.trim().is_empty()
    {
        let name = name.trim().to_string();
        window.send(player_commands, PlayerCommand::RenameFleet { fleet, name });
    }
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

fn draw_ships(ui: &mut Ui, context: &DetailsContext, summary: &FleetSummary) {
    ui.heading("Ships");
    if summary.ships.is_empty() {
        ui.label("Nobody has joined yet");
    }
    let templates = context.ship_templates.get();
    for (id, amount) in &summary.templates {
        let Some(template) = templates.get_latest(id) else {
            continue;
        };
        let design = &template.design;
        ui.horizontal(|ui| {
            ui.add(context.icons.ship_hulls[&design.hull]);
            ui.label(format!("{amount} x {}", design.name));
        });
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
