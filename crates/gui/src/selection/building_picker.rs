use crate::selection::our_buildings::OurBuildings;
use bevy::prelude::{Res, ResMut, State};
use bevy_egui::EguiContexts;
use bevy_egui::egui::{CursorIcon, Id, Key, LayerId, PopupAnchor, TextWrapMode, Tooltip};
use common::constants::BevyResult;
use common::states::MouseCursorOverUiState;
use common::types::trade_assignment::TradeJob;
use player_input::{BuildingJob, BuildingPicker};

/// Changes what the mouse looks like while the player is looking for a building, and tells them which one they'd pick.
pub fn draw_building_picker(
    mut egui: EguiContexts,
    mut picker: ResMut<BuildingPicker>,
    mouse_cursor_over_ui: Res<State<MouseCursorOverUiState>>,
    our_buildings: OurBuildings,
) -> BevyResult {
    let Some(job) = picker.job() else {
        return Ok(());
    };
    let context = egui.ctx_mut()?;
    if context.input(|x| x.key_pressed(Key::Escape)) {
        picker.cancel();
        return Ok(());
    }
    if mouse_cursor_over_ui.get() == &MouseCursorOverUiState::OverUI {
        return Ok(());
    }

    context.set_cursor_icon(CursorIcon::Crosshair);
    Tooltip::always_open(
        context.clone(),
        LayerId::background(),
        Id::new("building picker"),
        PopupAnchor::Pointer,
    )
    .gap(16.0)
    .show(|ui| {
        // It would remember the size of whatever it has shown before
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        match picker.hovered() {
            Some(building) => ui.strong(our_buildings.name_of(building)),
            None => ui.label(match job {
                BuildingJob::Trade(TradeJob::Supplier) => "Click on a station or generator",
                BuildingJob::Trade(TradeJob::Seller | TradeJob::StationTrader) => {
                    "Click on a station"
                }
                BuildingJob::Recycle => "Click on a station with a recycling module",
            }),
        };
        ui.weak("Esc to cancel");
    });
    Ok(())
}
