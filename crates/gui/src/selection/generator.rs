use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::supply_box::draw_supply_box;
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::Ui;
use common::components::Generator;
use common::constants::{
    DEFENSE_MODULES_PER_NORMAL_MODULE, ENERGY_CELLS_PER_MODULE_AND_MINUTE,
    ENERGY_CELLS_PER_SECTOR_AND_MINUTE,
};
use common::energy_demand::ConnectedModules;
use game_data::ENERGY_CELL_ITEM_ID;
use player_commands::{PlayerCommand, PlayerCommandWriter};

fn describe_demand(modules: ConnectedModules) -> String {
    let ConnectedModules { normal, defense } = modules;
    let mut text = format!(
        "{ENERGY_CELLS_PER_SECTOR_AND_MINUTE} for the sector, and {ENERGY_CELLS_PER_MODULE_AND_MINUTE} for each of the {normal} modules inside"
    );
    if defense > 0 {
        text += &format!(
            ".\n{defense} defense modules only need as much as {} others",
            f64::from(defense) / f64::from(DEFENSE_MODULES_PER_NORMAL_MODULE)
        );
    }
    text
}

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

    let has_asteroids = context
        .sectors_with_asteroids
        .contains(sector_entity.into());

    if item.owner.is_some() {
        ui.label(match energy_cells / cells_per_minute {
            0 => "Runs dry in less than a minute".to_string(),
            1 => "Lasts for another minute".to_string(),
            minutes => format!("Lasts for another {minutes} minutes"),
        });
    } else {
        ui.colored_label(WARNING_COLOR, "Dormant, so the sector is neutral");
        ui.label(if has_asteroids {
            "Whoever delivers energy cells claims it."
        } else {
            "Whoever delivers energy cells claims it, including all the stations."
        });
    }

    if has_asteroids {
        ui.label("The asteroids in this sector would destroy any station.");
    }

    ui.label(format!("Needs {cells_per_minute} energy cells per minute"))
        .on_hover_text(describe_demand(demand.modules_in(sector_entity)));

    // Nobody helps their competition
    if item.owner.is_none_or(|x| player_commands.owns(x)) {
        let sector = sector.coordinate;
        draw_supply_box(
            ui,
            item.entity,
            &generator.suppliers,
            player_commands,
            |is_enabled| PlayerCommand::SupplyGenerator { sector, is_enabled },
        );
    }
}
