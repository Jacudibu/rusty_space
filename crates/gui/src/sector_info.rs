use bevy::app::{App, Plugin};
use bevy::prelude::{Name, Query, Res, With};
use bevy_egui::egui::Align2;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use common::components::{Faction, Owner};
use common::constants::BevyResult;
use common::types::entity_id_map::FactionIdMap;
use player_input::MouseCursor;

/// Displays the sector and the position the mouse is pointing at.
pub struct SectorInfoPlugin;
impl Plugin for SectorInfoPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, draw_sector_info);
    }
}

fn draw_sector_info(
    mut context: EguiContexts,
    mouse_cursor: Res<MouseCursor>,
    owners: Query<&Owner>,
    factions: Query<&Name, With<Faction>>,
    faction_ids: Res<FactionIdMap>,
) -> BevyResult {
    let Some(sector_pos) = &mouse_cursor.sector_space else {
        return Ok(());
    };

    egui::Window::new("Sector Info")
        .anchor(Align2::CENTER_TOP, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context.ctx_mut()?, |ui| {
            ui.set_width(120.0);
            ui.vertical_centered(|ui| {
                ui.label(format!(
                    "Sector {}/{}",
                    sector_pos.coordinates.x, sector_pos.coordinates.y
                ));
                let owner = owners.get(sector_pos.sector_position.sector.into()).ok();
                let name = owner
                    .and_then(|x| faction_ids.get_entity(&x.faction_id))
                    .and_then(|x| factions.get(x.into()).ok());
                ui.label(name.map_or("Neutral", |x| x.as_str()));
                ui.label(format!(
                    "[x: {:>4.0} | y: {:>4.0}]",
                    sector_pos.sector_position.local_position.x,
                    sector_pos.sector_position.local_position.y,
                ))
            });
        });

    Ok(())
}
