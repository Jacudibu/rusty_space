use bevy::ecs::system::SystemParam;
use bevy::math::StableInterpolate;
use bevy::prelude::{Real, Res, ResMut, Resource, Time, Vec2};
use bevy_egui::egui::{
    Color32, Context, LayerId, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, UiBuilder, vec2,
};
use common::constants::{SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
use common::types::map_layout::MapLayout;
use common::types::sector_size::SectorSize;
use hexx::Hex;

pub const BUBBLE_COLOR: Color32 = Color32::from_rgb(9, 11, 24);
pub const BUBBLE_BORDER_COLOR: Color32 = Color32::from_rgb(45, 55, 100);

/// How far the bubbles move if the mouse is at the edge of the window, compared to [SECTOR_SIZE].
const MAX_SHIFT: f32 = SECTOR_SIZE * 0.15;

/// What's behind the main menu and the loading screen, so that one of them turns into the other one.
#[derive(SystemParam)]
pub struct Background<'w> {
    map_layout: Res<'w, MapLayout>,
    time: Res<'w, Time<Real>>,
    view: ResMut<'w, BackgroundView>,
}

/// Follows the mouse. Goes from -1.0 to 1.0 on both axes, with zero being the center of the window.
#[derive(Resource, Default)]
pub struct BackgroundView(Vec2);

impl Background<'_> {
    /// Fills the entire window. Whatever is added to the result ends up in front of it.
    pub fn draw(&mut self, context: &Context) -> Ui {
        let window = context.viewport_rect();
        let ui = Ui::new(
            context.clone(),
            "Background".into(),
            UiBuilder::new()
                .layer_id(LayerId::background())
                .max_rect(window),
        );
        // Following the mouse with a slight delay looks a lot smoother
        let mouse = relative_mouse_position(context.pointer_latest_pos(), window);
        self.view
            .0
            .smooth_nudge(&mouse, 5.0, self.time.delta_secs());
        draw_background(ui.painter(), window, &self.map_layout, self.view.0);
        ui
    }
}

pub fn draw_title(ui: &mut Ui) {
    let title = RichText::new("Rusty Space").size(40.0);
    ui.label(title.color(Color32::WHITE));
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
            .edges_of(SectorSize::NORMAL)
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
    map_layout.is_within_sector(
        SectorSize::NORMAL,
        (position - center) / SECTOR_AREA_PERCENTAGE,
    )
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
