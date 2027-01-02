//! All windows of the game.

mod background;
mod button_bar;
mod closed_gates;
mod context_menu;
mod dev_tools;
mod fleets;
mod game_menu;
mod icon_editor;
mod icons;
mod input;
mod loading_screen;
mod main_menu;
mod multiplayer_menu;
mod notices;
mod overview;
mod performance;
mod production_rates;
mod right_side;
mod save_menu;
mod scroll_area;
mod sector_info;
mod selection;
mod ship_stats;
mod ship_templates;
mod station_window;
mod supply_and_demand;

pub use multiplayer_menu::PlayerNamePath;
pub use save_menu::QuicksavePath;

use bevy::app::{App, Plugin, Startup};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::{Camera, Camera2d, Commands, IntoScheduleConfigs, ResMut};
use bevy_egui::egui::Shadow;
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiPlugin, PrimaryEguiContext};
use common::constants::BevyResult;

/// Displays what's going on in the universe, and lets the player change it.
pub struct GuiPlugin;
impl Plugin for GuiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default());
        app.init_resource::<background::BackgroundView>();
        app.add_systems(Startup, (spawn_egui_camera, set_style).chain());
        app.add_plugins((
            icons::IconPlugin,
            input::InputPlugin,
            right_side::RightSidePlugin,
            closed_gates::ClosedGatePlugin,
            dev_tools::DevToolsPlugin,
            supply_and_demand::SupplyAndDemandPlugin,
        ));
        app.add_plugins((
            button_bar::ButtonBarPlugin,
            context_menu::ContextMenuPlugin,
            fleets::FleetPlugin,
            game_menu::GameMenuPlugin,
            loading_screen::LoadingScreenPlugin,
            main_menu::MainMenuPlugin,
            multiplayer_menu::MultiplayerMenuPlugin,
            notices::NoticePlugin,
            overview::OverviewPlugin,
            performance::PerformancePlugin,
            save_menu::SaveMenuPlugin,
            sector_info::SectorInfoPlugin,
            selection::SelectionPlugin,
            ship_templates::ShipTemplatePlugin,
            station_window::StationWindowPlugin,
        ));
    }
}

fn spawn_egui_camera(mut commands: Commands, mut egui_global_settings: ResMut<EguiGlobalSettings>) {
    egui_global_settings.auto_create_primary_context = false;

    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        // Setting RenderLayers to none makes sure we won't render anything apart from the UI.
        RenderLayers::none(),
        Camera {
            order: 999,
            ..Default::default()
        },
    ));
}

fn set_style(mut contexts: EguiContexts) -> BevyResult {
    contexts
        .ctx_mut()?
        .all_styles_mut(|style| style.visuals.window_shadow = Shadow::NONE);
    Ok(())
}
