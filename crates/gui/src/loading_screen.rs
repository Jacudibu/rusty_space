use bevy::app::{App, Plugin};
use bevy::math::StableInterpolate;
use bevy::prelude::{
    Commands, IntoScheduleConfigs, Local, OnEnter, Real, Res, Resource, State, Time, Vec2, in_state,
};
use bevy_egui::egui::{
    Color32, LayerId, Painter, Pos2, ProgressBar, Rect, RichText, Shape, Stroke, Ui, UiBuilder,
    vec2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::{BevyResult, SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
use common::states::ApplicationState;
use common::types::map_layout::MapLayout;
use hexx::Hex;
use save_games::{LoadingProgress, LoadingState};
use std::time::SystemTime;

/// One of these is displayed every time. All of it is described in `docs/design/map.md`.
const LORE: [&str; 8] = [
    "Space isn't endless. It's made of bubbles, and each one of them is only stable within a certain range.",
    "There's nothing beyond the edge of a bubble. That's where every ship comes to a halt.",
    "Gates are the only connection between two bubbles.",
    "Some gates only open once somebody has delivered enough goods. Nobody has ever managed to close one again.",
    "Some bubbles can only be reached through certain others, which turns those into natural choke points.",
    "Some bubbles only have a single gate and nothing of value. That makes them a comparatively safe place to build something.",
    "There's an ancient generator in every bubble. Nobody knows who built them, or whether the bubbles would even exist without them.",
    "Whoever delivers energy cells to a generator owns the entire bubble, until there's nothing left inside.",
];

const BUBBLE_COLOR: Color32 = Color32::from_rgb(9, 11, 24);
const BUBBLE_BORDER_COLOR: Color32 = Color32::from_rgb(45, 55, 100);
const PROGRESS_COLOR: Color32 = Color32::from_rgb(60, 85, 170);

/// How far the bubbles move if the mouse is at the edge of the window, compared to [SECTOR_SIZE].
const MAX_SHIFT: f32 = SECTOR_SIZE * 0.15;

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
    time: Res<Time<Real>>,
    mut view: Local<Vec2>,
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
    // Following the mouse with a slight delay looks a lot smoother
    let mouse = relative_mouse_position(ctx.pointer_latest_pos(), window);
    view.smooth_nudge(&mouse, 5.0, time.delta_secs());
    draw_background(ui.painter(), window, &map_layout, *view);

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
        LoadingState::Gates | LoadingState::UnexploredGates => "Connecting gates",
        LoadingState::Stations => "Building stations",
        LoadingState::Ships => "Launching ships",
        LoadingState::References => "Handing out orders",
        LoadingState::Done => "Done",
    }
}

/// Goes from -1.0 to 1.0 on both axes, with zero being the center of the window.
fn relative_mouse_position(mouse: Option<Pos2>, window: Rect) -> Vec2 {
    let Some(mouse) = mouse else {
        return Vec2::ZERO;
    };
    let position = (mouse - window.center()) / (window.size() * 0.5);
    Vec2::new(position.x, position.y).clamp(Vec2::NEG_ONE, Vec2::ONE)
}

/// Draws a small part of the map, with the bubbles being windows to the stars behind them.
///
/// Everything moves into the opposite direction of the view. Stars are further away, so they don't move as much.
fn draw_background(painter: &Painter, window: Rect, map_layout: &MapLayout, view: Vec2) {
    painter.rect_filled(window, 0.0, Color32::BLACK);

    // The sector in the center is as big as the window
    let scale = window.size().min_elem() * 0.5 / SECTOR_SIZE;
    let to_window = |x: Vec2| window.center() + scale * vec2(x.x, x.y);
    let bubble_shift = -MAX_SHIFT * view;

    for hex in Hex::ZERO.range(3) {
        let center = map_layout.hex_layout.hex_to_world_pos(hex) + bubble_shift;
        let corners = map_layout
            .hex_edge_vertices
            .map(|[corner, _]| to_window(center + corner));
        painter.add(Shape::convex_polygon(
            corners.into(),
            BUBBLE_COLOR,
            Stroke::new(2.0, BUBBLE_BORDER_COLOR),
        ));
    }

    // A linear congruential generator, so that we get the same stars during every frame
    let mut state: u32 = 42;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / (1 << 24) as f32
    };
    let visible_area = Vec2::new(window.width(), window.height()) / scale + 2.0 * MAX_SHIFT;

    for _ in 0..400 {
        let position = visible_area * (Vec2::new(random(), random()) - 0.5);
        let closeness = random();
        let position = position + bubble_shift * closeness * 0.6;

        if is_within_any_bubble(position - bubble_shift, map_layout) {
            painter.circle_filled(
                to_window(position),
                0.5 + closeness,
                Color32::from_white_alpha((closeness * 120.0) as u8),
            );
        }
    }
}

/// There's nothing in between the bubbles, not even stars.
fn is_within_any_bubble(position: Vec2, map_layout: &MapLayout) -> bool {
    let layout = &map_layout.hex_layout;
    let center = layout.hex_to_world_pos(layout.world_pos_to_hex(position));
    map_layout.is_within_sector((position - center) / SECTOR_AREA_PERCENTAGE)
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy_egui::egui::{Context, pos2};
    use rstest::rstest;

    fn window() -> Rect {
        Rect::from_min_size(pos2(100.0, 0.0), vec2(1000.0, 500.0))
    }

    #[rstest]
    #[case::center(Some(pos2(600.0, 250.0)), Vec2::ZERO)]
    #[case::top_left(Some(pos2(100.0, 0.0)), Vec2::NEG_ONE)]
    #[case::right(Some(pos2(1100.0, 250.0)), Vec2::X)]
    #[case::outside_of_the_window(Some(pos2(5000.0, 5000.0)), Vec2::ONE)]
    #[case::no_mouse(None, Vec2::ZERO)]
    fn mouse_position_is_relative_to_the_window(
        #[case] mouse: Option<Pos2>,
        #[case] expected: Vec2,
    ) {
        assert_eq!(expected, relative_mouse_position(mouse, window()));
    }

    /// Returns the center of the first bubble, and the average position of all stars.
    fn draw(view: Vec2) -> (Vec2, Vec2) {
        let average = |positions: &[Pos2]| {
            let sum: Vec2 = positions.iter().map(|x| Vec2::new(x.x, x.y)).sum();
            sum / positions.len() as f32
        };

        let context = Context::default();
        let layer = LayerId::background();
        draw_background(
            &context.layer_painter(layer),
            window(),
            &MapLayout::default(),
            view,
        );
        context.graphics(|graphics| {
            let shapes = graphics.get(layer).unwrap().all_entries();
            let mut bubbles = Vec::new();
            let mut stars = Vec::new();
            for shape in shapes {
                match &shape.shape {
                    Shape::Path(path) => bubbles.push(average(&path.points)),
                    Shape::Circle(circle) => stars.push(circle.center),
                    _ => {}
                }
            }
            (bubbles[0], average(&stars))
        })
    }

    #[test]
    fn stars_do_not_move_as_far_as_the_bubbles() {
        let (bubble, stars) = draw(Vec2::ZERO);
        let (moved_bubble, moved_stars) = draw(Vec2::X);

        assert_eq!(bubble.y, moved_bubble.y);
        assert!(moved_bubble.x < bubble.x);
        assert!(moved_stars.x < stars.x);
        assert!(stars.x - moved_stars.x < bubble.x - moved_bubble.x);
    }
}
