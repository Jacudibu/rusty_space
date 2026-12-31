use crate::fleets::overview::FleetSummary;
use crate::fleets::{FleetOverview, FleetWindow};
use crate::icons::UiIcons;
use crate::scroll_area::draw_visible_rows_of_height;
use crate::station_window::{WARNING_COLOR, draw_close_button};
use bevy::prelude::{Query, Res, ResMut};
use bevy_egui::EguiContexts;
use bevy_egui::egui::{self, Align, Align2, CursorIcon, Label, Layout, Sense, Ui, Vec2};
use common::components::Guns;
use common::constants::BevyResult;
use common::session_data::{Fleet, Fleets};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use player_commands::PlayerCommandWriter;
use player_input::{SelectedShips, Selection};

const WIDTH: f32 = 300.0;
/// Above the first and below the second line of a fleet.
const ROW_PADDING: f32 = 6.0;
/// There should still be enough space for the map.
const MAX_PART_OF_SCREEN: f32 = 0.6;

/// Lists all fleets of the player. A click on one of them selects it.
#[allow(clippy::too_many_arguments)]
pub fn draw_list(
    mut egui: EguiContexts,
    mut window: ResMut<FleetWindow>,
    overview: FleetOverview,
    fleets: Res<Fleets>,
    icons: Res<UiIcons>,
    selected_ships: SelectedShips,
    guns: Query<&Guns>,
    mut selection: Selection,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    if !window.is_open {
        return Ok(());
    }
    let ours = window.fleets(&player_commands, &fleets);
    let summaries = overview.summarize();

    let context = egui.ctx_mut()?;
    let max_height = context.content_rect().height() * MAX_PART_OF_SCREEN;
    egui::Window::new("Fleets")
        .anchor(Align2::RIGHT_BOTTOM, Vec2::ZERO)
        .title_bar(false)
        .resizable(false)
        .show(context, |ui| {
            ui.set_width(WIDTH);
            ui.horizontal(|ui| {
                ui.heading("Fleets");
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if draw_close_button(ui) {
                        window.is_open = false;
                    }
                });
            });
            ui.separator();

            if ours.is_empty() {
                ui.weak("There aren't any fleets.");
            }
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .min_scrolled_height(max_height)
                .show(ui, |ui| {
                    // There are two lines for each of them
                    let height = 2.0 * ui.spacing().interact_size.y + ROW_PADDING;
                    draw_visible_rows_of_height(ui, height, ours.len(), |ui, index| {
                        let (id, fleet) = &ours[index];
                        let row = ui.interact(ui.max_rect(), ui.id().with(id), Sense::click());
                        let visuals = ui.visuals();
                        let color = if selection.fleet() == Some(*id) {
                            Some(visuals.selection.bg_fill)
                        } else {
                            (row.hovered()).then_some(visuals.widgets.hovered.weak_bg_fill)
                        };
                        if let Some(color) = color {
                            let radius = visuals.widgets.hovered.corner_radius;
                            ui.painter().rect_filled(row.rect, radius, color);
                        }
                        // Being able to mark the text would get in the way of clicking on it
                        ui.style_mut().interaction.selectable_labels = false;
                        if selection.fleet() == Some(*id) {
                            let color = ui.visuals().strong_text_color();
                            ui.visuals_mut().override_text_color = Some(color);
                        }
                        draw_fleet(ui, &overview, &icons, fleet, &summaries.of(*id));
                        if row.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            selection.replace_with_fleet(*id);
                        }
                    });
                });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(match summaries.in_reserve() {
                    0 => "No ships in the fleet reserve".to_string(),
                    1 => "1 ship in the fleet reserve".to_string(),
                    x => format!("{x} ships in the fleet reserve"),
                })
                .on_hover_text(
                    "Fleets with missing ships take them from there. Ships need the role \"Fleet Reserve\" for that.",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = ui
                        .button("New Fleet")
                        .on_hover_text("All selected warships are going to join it");
                    if button.clicked() {
                        let ships = selected_ships.iter();
                        let ships = ships.filter(|(entity, ..)| guns.contains(*entity));
                        let mut ships: Vec<_> = ships.map(|(_, ship, _)| ship.id()).collect();
                        ships.sort_unstable();
                        window.create_fleet(&mut player_commands, &fleets, ships, true);
                    }
                });
            });
        });
    Ok(())
}

fn draw_fleet(
    ui: &mut Ui,
    overview: &FleetOverview,
    icons: &UiIcons,
    fleet: &Fleet,
    summary: &FleetSummary,
) {
    ui.add_space(4.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(ROW_PADDING / 2.0);
        ui.horizontal(|ui| {
            ui.strong(&fleet.name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                for (hull, amount) in &summary.hulls {
                    ui.label(amount.to_string());
                    ui.add(icons.ship_hulls[hull]);
                }
            });
        });
        ui.horizontal(|ui| {
            let mut order = overview.describe_activity(fleet);
            let is_busy = !fleet.is_resupplying();
            let next_orders = fleet.orders().len().saturating_sub(is_busy.into());
            if next_orders > 0 {
                order = format!("{order} (+{next_orders})");
            }
            if !fleet.supplies.is_requesting_ships {
                order = format!("{order}, requests no ships");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                draw_amount(ui, fleet, summary);
                if let Some(hull) = summary.hull() {
                    ui.label(format!("Hull {hull} %"));
                }
                // The numbers matter more than the end of a long name
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(order).truncate());
                });
            });
        });
    });
}

/// Fleets without a plan are never incomplete.
fn draw_amount(ui: &mut Ui, fleet: &Fleet, summary: &FleetSummary) {
    let present = summary.present();
    let wanted: u32 = fleet.wanted_ships().values().sum();
    if wanted == 0 {
        match present {
            0 => ui.weak("No ships"),
            1 => ui.label("1 ship"),
            x => ui.label(format!("{x} ships")),
        };
        return;
    }
    let text = format!("{present} / {wanted} ships");
    match summary.count_missing(fleet) {
        0 => ui.label(text),
        _ => ui.colored_label(WARNING_COLOR, text),
    };
}
