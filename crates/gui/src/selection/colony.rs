use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::station_window::WARNING_COLOR;
use bevy::prelude::Entity;
use bevy_egui::egui::{Button, Ui};
use common::components::celestials::Celestial;
use common::simulation_time::SimulationTimestamp;
use game_data::{ConstructableModuleId, SPACEPORT_ID};
use player_commands::{PlayerCommand, PlayerCommandWriter};

const SPACEPORT: ConstructableModuleId = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);

/// Lets the player settle on a planet that's still free, or tells why that's not possible.
pub fn draw_free_planet(
    ui: &mut Ui,
    context: &DetailsContext,
    planet: Entity,
    celestial: &Celestial,
    player_commands: &mut PlayerCommandWriter,
) {
    let result = (context.free_planets).check(player_commands.faction(), planet);
    let button = ui.add_enabled(result.is_ok(), Button::new("Found Colony"));
    if let Err(error) = result {
        button.on_disabled_hover_text(error.to_string());
        return;
    }

    let button = button.on_hover_ui(|ui| {
        ui.label("Places the construction site for a spaceport, which needs:");
        let items = &context.game_data.items;
        for (item, amount) in context
            .constructable_modules
            .required_materials([SPACEPORT], None)
        {
            ui.label(format!("- {amount} x {}", items[item].name));
        }
    });
    if button.clicked() {
        let planet = celestial.id;
        player_commands.send(PlayerCommand::FoundColony { planet });
    }
}

/// Tells who has settled on a planet, and for how long it's reserved if the spaceport isn't finished yet.
pub fn draw_owner(ui: &mut Ui, context: &DetailsContext, colony: &SelectableComponentsItem) {
    ui.separator();
    let faction = colony.owner.and_then(|x| {
        let faction = context.faction_ids.get_entity(&x.faction_id)?;
        Some(context.name_of(faction))
    });
    ui.heading(format!("Colony of {}", faction.unwrap_or("[Unknown]")));

    let site = colony.station.and_then(|x| x.construction_site);
    let Some((site, deadlines)) = site.and_then(|x| context.new_colonies.get(x.into()).ok()) else {
        return;
    };
    let progress = deadlines.progress(site, &context.constructable_modules);
    ui.label(format!("Under construction ({:.0} %)", progress * 100.0));

    let warnings = [
        (deadlines.delivery, "Next delivery needed within"),
        (
            deadlines.construction,
            "Construction has to continue within",
        ),
    ];
    for (deadline, text) in warnings {
        if let Some(deadline) = deadline {
            let time = format_remaining_time(context, deadline);
            ui.colored_label(WARNING_COLOR, format!("{text} {time}"))
                .on_hover_text("Otherwise, the construction site disappears with everything in it");
        }
    }
}

/// In minutes and seconds.
fn format_remaining_time(context: &DetailsContext, deadline: SimulationTimestamp) -> String {
    let now = context.simulation_time.now();
    let seconds = now.remaining_time(deadline).as_millis().div_ceil(1000);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
