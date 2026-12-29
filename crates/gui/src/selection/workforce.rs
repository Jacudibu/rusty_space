use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::supply_box::draw_command_box;
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::{Response, Ui};
use common::components::Workforce;
use common::constants::MILLISECONDS_PER_MINUTE;
use common::simulation_time::Milliseconds;
use common::types::persistent_entity_id::PersistentStationId;
use common::workforce_demand::{Supply, Workers};
use player_commands::{PlayerCommand, PlayerCommandWriter};
use std::cmp::Ordering;

/// Tells how happy the workers are and what they are missing. Owners decide what they get.
pub fn draw_workforce(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    workforce: &Workforce,
    our_station: Option<PersistentStationId>,
    player_commands: &mut PlayerCommandWriter,
) {
    let demand = &context.workforce_demand;
    let workers = demand.workers_of(item.production, item.shipyard);
    if workers.modules() == 0 {
        return;
    }

    ui.heading("Workforce");
    draw_happiness(ui, &workers, workforce);
    for supply in workers.supplies() {
        ui.horizontal(|ui| {
            let id = supply.item;
            let name = &context.game_data.items[id].name;
            let share = to_percent(workers.happiness_with([supply]));
            let label = format!("{name} (+{share} %)");

            let is_enabled = !workforce.declined_supplies.contains(&id);
            let is_enabled = if let Some(station) = our_station {
                draw_command_box(
                    ui,
                    ("supplies for workers", item.entity, id),
                    &label,
                    is_enabled,
                    player_commands,
                    |is_enabled| PlayerCommand::SupplyWorkforce {
                        station,
                        item: id,
                        is_enabled,
                    },
                )
            } else {
                ui.label(label);
                is_enabled
            };
            if is_enabled {
                draw_supply(ui, context, item, workforce, supply).on_hover_text(format!(
                    "They need {} per minute",
                    supply.units_per_minute()
                ));
            }
        });
    }
}

fn draw_happiness(ui: &mut Ui, workers: &Workers, workforce: &Workforce) {
    let supplies = workers.supplies();
    let target = workers.happiness_with(supplies.filter(|x| workforce.is_supplied_with(&x.item)));
    let happiness = to_percent(workforce.happiness);
    let change = match workforce.happiness.cmp(&target) {
        Ordering::Less => format!(", rising to {} %", to_percent(target)),
        Ordering::Equal => String::new(),
        Ordering::Greater => format!(", sinking to {} %", to_percent(target)),
    };
    ui.label(format!("Happiness: {happiness} %{change}"))
        .on_hover_text("Completely happy workers are twice as fast");
    if happiness > 0 {
        ui.label(format!("Everything is done {happiness} % faster"));
    }
}

/// Tells how long it lasts, or that there isn't any.
fn draw_supply(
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
        0 => "less than a minute left".to_string(),
        1 => "1 minute left".to_string(),
        minutes => format!("{minutes} minutes left"),
    })
}

fn to_percent(happiness: u32) -> u32 {
    happiness * 100 / Workforce::MAX_HAPPINESS
}
