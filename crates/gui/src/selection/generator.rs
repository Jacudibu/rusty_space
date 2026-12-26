use crate::build_order::WARNING_COLOR;
use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{Checkbox, Ui};
use common::components::Generator;
use common::constants::{ENERGY_CELLS_PER_MODULE_AND_MINUTE, ENERGY_CELLS_PER_SECTOR_AND_MINUTE};
use game_data::ENERGY_CELL_ITEM_ID;
use player_commands::{PlayerCommand, PlayerCommandWriter};

/// Tells how long the sector is going to last, and lets the player decide whether anyone should do something about it.
pub fn draw_generator(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    generator: &Generator,
    player_commands: &mut PlayerCommandWriter,
) {
    let Some((sector_entity, sector)) = item
        .position
        .and_then(|x| Some((x.sector, context.sectors.get(x.sector.into()).ok()?)))
    else {
        return;
    };
    let demand = &context.energy_demand;
    let cells_per_minute = demand.cells_per_minute(sector_entity);
    let energy_cells = item
        .inventory
        .and_then(|x| x.get(&ENERGY_CELL_ITEM_ID))
        .map_or(0, |x| x.current);

    if item.owner.is_some() {
        ui.label(match energy_cells / cells_per_minute {
            0 => "Runs dry in less than a minute".to_string(),
            1 => "Lasts for another minute".to_string(),
            minutes => format!("Lasts for another {minutes} minutes"),
        });
    } else {
        ui.colored_label(WARNING_COLOR, "Dormant, so the sector is neutral");
        ui.label("Whoever delivers energy cells claims it, including all the stations.");
    }

    ui.label(format!("Needs {cells_per_minute} energy cells per minute"))
        .on_hover_text(format!(
            "{ENERGY_CELLS_PER_SECTOR_AND_MINUTE} for the sector, and {ENERGY_CELLS_PER_MODULE_AND_MINUTE} for each of the {} modules inside",
            demand.modules_in(sector_entity)
        ));

    // Nobody helps their competition
    if item.owner.is_none_or(|x| player_commands.owns(x)) {
        let faction = player_commands.faction();
        let mut is_enabled = generator.suppliers.contains(&faction);
        let checkbox = Checkbox::new(&mut is_enabled, "Supplied by our traders");
        if ui.add(checkbox).changed() {
            player_commands.send(PlayerCommand::SupplyGenerator {
                sector: sector.coordinate,
                is_enabled,
            });
        }
    }
}
