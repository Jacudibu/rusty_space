use crate::background::{Background, draw_title};
use bevy::app::{App, Plugin};
use bevy::prelude::{Commands, IntoScheduleConfigs, OnEnter, Res, Resource, State, in_state};
use bevy_egui::egui::{Color32, ProgressBar, Rect, RichText, UiBuilder, vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::ApplicationState;
use save_games::{LoadingProgress, LoadingState};
use std::time::SystemTime;

/// One of these is displayed every time. All of it is described in `docs/design/map.md`.
const LORE: [&str; 9] = [
    "Space isn't endless. It's made of bubbles, and each one of them is only stable within a certain range.",
    "There's nothing beyond the edge of a bubble. That's where every ship comes to a halt.",
    "Gates are the only connection between two bubbles.",
    "Some gates only open once somebody has delivered enough goods. Nobody has ever managed to close one again.",
    "Some bubbles can only be reached through certain others, which turns those into natural choke points.",
    "Some bubbles only have a single gate and nothing of value. That makes them a comparatively safe place to build something.",
    "There's an ancient generator in every bubble. Nobody knows who built them, or whether the bubbles would even exist without them.",
    "Asteroids destroy every station sooner or later. The ancient generators don't even have a scratch.",
    "Whoever delivers energy cells to a generator owns the entire bubble, until there's nothing left inside.",
];

const PROGRESS_COLOR: Color32 = Color32::from_rgb(60, 85, 170);

/// Fills the entire window until the universe has been loaded.
pub struct LoadingScreenPlugin;
impl Plugin for LoadingScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(ApplicationState::LoadingUniverse), choose_lore);
        app.add_systems(
            EguiPrimaryContextPass,
            draw_loading_screen.run_if(in_state(ApplicationState::LoadingUniverse)),
        );
    }
}

#[derive(Resource)]
struct DisplayedLore(&'static str);

fn choose_lore(mut commands: Commands) {
    // As good as any other random number, since it doesn't affect the simulation
    let time = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    let index = time.as_micros() % LORE.len() as u128;
    commands.insert_resource(DisplayedLore(LORE[index as usize]));
}

fn draw_loading_screen(
    mut context: EguiContexts,
    state: Res<State<LoadingState>>,
    progress: Res<LoadingProgress>,
    lore: Res<DisplayedLore>,
    mut background: Background,
) -> BevyResult {
    let mut ui = background.draw(context.ctx_mut()?);
    let content = Rect::from_center_size(ui.max_rect().center(), vec2(400.0, 200.0));
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        ui.vertical_centered(|ui| {
            draw_title(ui);
            ui.add_space(20.0);
            // The progress bar would be somewhere else for every text without a fixed size
            ui.allocate_ui(vec2(content.width(), 80.0), |ui| {
                ui.set_min_height(80.0);
                ui.label(RichText::new(lore.0).size(16.0).color(Color32::LIGHT_GRAY));
            });
            ui.add(
                ProgressBar::new(progress.fraction())
                    .fill(PROGRESS_COLOR)
                    .show_percentage(),
            );
            ui.label(describe(state.get()));
        });
    });

    Ok(())
}

fn describe(state: &LoadingState) -> &'static str {
    match state {
        LoadingState::Initialize => "Creating the universe",
        LoadingState::Sectors => "Inflating bubbles",
        LoadingState::Gates | LoadingState::UnexploredGates | LoadingState::EvilGates => {
            "Connecting gates"
        }
        LoadingState::Stations => "Building stations",
        LoadingState::Ships => "Launching ships",
        LoadingState::CargoCrates | LoadingState::Wrecks => "Picking up what's left",
        LoadingState::References => "Handing out orders",
        LoadingState::Done => "Done",
    }
}
