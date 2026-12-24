use bevy::app::{App, Plugin};
use bevy::prelude::{Commands, IntoScheduleConfigs, OnEnter, Res, Resource, State, Vec2, in_state};
use bevy_egui::egui::{
    Color32, LayerId, Painter, ProgressBar, Rect, RichText, Shape, Stroke, Ui, UiBuilder, vec2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::{BevyResult, SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
use common::states::ApplicationState;
use common::types::map_layout::MapLayout;
use hexx::Hex;
use std::time::SystemTime;
use universe_loader::{LoadingProgress, LoadingState};

/// One of these is displayed every time. All of it is described in `docs/design/map.md`.
const LORE: [&str; 5] = [
    "Space isn't endless. It's made of bubbles, and each one of them is only stable within a certain range.",
    "There's nothing beyond the edge of a bubble. That's where every ship comes to a halt.",
    "Gates are the only connection between two bubbles.",
    "Some bubbles can only be reached through certain others, which turns those into natural choke points.",
    "Some bubbles are empty, except for a single gate that leads elsewhere. That makes them a comparatively safe place to build something.",
];

const BUBBLE_COLOR: Color32 = Color32::from_rgb(9, 11, 24);
const BUBBLE_BORDER_COLOR: Color32 = Color32::from_rgb(45, 55, 100);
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
    map_layout: Res<MapLayout>,
) -> BevyResult {
    let ctx = context.ctx_mut()?;
    let window = ctx.viewport_rect();
    let mut ui = Ui::new(
        ctx.clone(),
        "Loading Screen".into(),
        UiBuilder::new()
            .layer_id(LayerId::background())
            .max_rect(window),
    );
    draw_background(ui.painter(), window, &map_layout);

    let content = Rect::from_center_size(window.center(), vec2(400.0, 200.0));
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Rusty Space")
                    .size(40.0)
                    .color(Color32::WHITE),
            );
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
        LoadingState::Gates => "Connecting gates",
        LoadingState::Stations => "Building stations",
        LoadingState::Ships => "Launching ships",
        LoadingState::References => "Handing out orders",
        LoadingState::Done => "Done",
    }
}

/// Draws a small part of the map, with stars everywhere but in between the bubbles.
fn draw_background(painter: &Painter, window: Rect, map_layout: &MapLayout) {
    painter.rect_filled(window, 0.0, Color32::BLACK);

    // The sector in the center always fits into the window
    let scale = window.size().min_elem() * 0.5 / SECTOR_SIZE;
    let to_window = |x: Vec2| window.center() + scale * vec2(x.x, x.y);

    // A linear congruential generator, so that the stars don't move all the time
    let mut state: u32 = 42;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / (1 << 24) as f32
    };

    for hex in Hex::ZERO.range(3) {
        let center = map_layout.hex_layout.hex_to_world_pos(hex);
        let corners = map_layout
            .hex_edge_vertices
            .map(|[corner, _]| to_window(center + corner));
        painter.add(Shape::convex_polygon(
            corners.into(),
            BUBBLE_COLOR,
            Stroke::new(2.0, BUBBLE_BORDER_COLOR),
        ));

        for _ in 0..50 {
            let position = SECTOR_SIZE * Vec2::new(random() * 2.0 - 1.0, random() * 2.0 - 1.0);
            let brightness = random();
            if map_layout.is_within_sector(position / SECTOR_AREA_PERCENTAGE) {
                painter.circle_filled(
                    to_window(center + position),
                    0.5 + brightness,
                    Color32::from_white_alpha((brightness * 120.0) as u8),
                );
            }
        }
    }
}
