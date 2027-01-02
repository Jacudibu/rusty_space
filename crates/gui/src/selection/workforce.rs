use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::supply_box::draw_command_box;
use crate::selection::widgets::{draw_expandable_title, shorten};
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::{Align, Image, Layout, Response, Ui};
use common::components::{IconPicture, Workforce};
use common::constants::MILLISECONDS_PER_MINUTE;
use common::simulation_time::Milliseconds;
use common::types::persistent_entity_id::PersistentStationId;
use common::workforce_demand::Supply;
use player_commands::{PlayerCommand, PlayerCommandWriter};

/// Tells how happy the workers are. A click shows what they want, and owners decide whether they get it.
pub fn draw_workforce(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    workforce: &Workforce,
    our_station: Option<PersistentStationId>,
    is_open: &mut bool,
    player_commands: &mut PlayerCommandWriter,
) {
    let demand = &context.workforce_demand;
    let workers = demand.workers_of(item.production, item.shipyard);
    if workers.modules() == 0 {
        return;
    }

    let supplies = workers.supplies();
    let target = workers.happiness_with(supplies.filter(|x| workforce.is_supplied_with(&x.item)));
    let (now, target) = (to_percent(workforce.happiness), to_percent(target));
    let value = match now == target {
        true => format!("{now} %"),
        false => format!("{now} % ➡ {target} %"),
    };
    let icon = context.icons.pictures[&mood_at(target)];
    let title = draw_expandable_title(ui, "Workforce", &value, icon, *is_open);
    let title = title.on_hover_text(format!(
        "Everything is done {now} % faster.\nCompletely happy workers are twice as fast."
    ));
    if title.clicked() {
        *is_open = !*is_open;
    }
    if *is_open {
        ui.indent("supplies for workers", |ui| {
            for supply in workers.supplies() {
                ui.horizontal(|ui| {
                    draw_supply(
                        ui,
                        context,
                        item,
                        workforce,
                        supply,
                        to_percent(workers.happiness_with([supply])),
                        our_station,
                        player_commands,
                    );
                });
            }
        });
    }
}

/// How they look like once they are as happy as they can be with what they get.
fn mood_at(percent: u32) -> IconPicture {
    match percent {
        0 => IconPicture::Miserable,
        1..=33 => IconPicture::Unhappy,
        34..=66 => IconPicture::Content,
        _ => IconPicture::Happy,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_supply(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    workforce: &Workforce,
    supply: Supply,
    share: u32,
    our_station: Option<PersistentStationId>,
    player_commands: &mut PlayerCommandWriter,
) {
    let id = supply.item;
    let label = format!("{} (+{share} %)", context.game_data.items[id].name);
    let icon = context.icons.items[&id];

    let is_enabled = !workforce.declined_supplies.contains(&id);
    let is_enabled = if let Some(station) = our_station {
        draw_command_box(
            ui,
            ("supplies for workers", item.entity, id),
            (Image::from(icon), label),
            is_enabled,
            player_commands,
            |is_enabled| PlayerCommand::SupplyWorkforce {
                station,
                item: id,
                is_enabled,
            },
        )
    } else {
        ui.add(icon);
        ui.label(label);
        is_enabled
    };
    if is_enabled {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            draw_remaining_time(ui, context, item, workforce, supply).on_hover_text(format!(
                "They need {} per minute",
                supply.units_per_minute()
            ));
        });
    }
}

/// Tells how long it lasts, or that there isn't any.
fn draw_remaining_time(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    workforce: &Workforce,
    supply: Supply,
) -> Response {
    let Some(supplied_until) = workforce.supplied_until.get(&supply.item) else {
        return ui.colored_label(WARNING_COLOR, "missing");
    };
    let now = context.simulation_time.now();
    let in_use = now.remaining_time(*supplied_until).as_millis() as Milliseconds;
    let in_stock = item.inventory.and_then(|x| x.get(&supply.item));
    let in_stock = Milliseconds::from(in_stock.map_or(0, |x| x.current));
    let duration = in_use + in_stock * supply.duration_per_unit();
    ui.label(match duration / MILLISECONDS_PER_MINUTE {
        0 => "< 1 min".to_string(),
        minutes => format!("{} min", shorten(minutes as u32)),
    })
}

fn to_percent(happiness: u32) -> u32 {
    happiness * 100 / Workforce::MAX_HAPPINESS
}
