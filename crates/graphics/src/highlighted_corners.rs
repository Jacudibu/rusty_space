use crate::svg::Svg;
use bevy::image::Image;
use bevy::math::{Rect, Vec2};
use resvg::tiny_skia::{self, Paint, Pixmap, Transform};

/// The images of selected entities are larger on every side, as they need some space for the corners.
pub const BORDER: f32 = 3.0;

/// Draws the SVG surrounded by highlighted corners.
#[must_use]
pub fn generate(svg: &Svg, pixels_per_unit: f32) -> Image {
    let size = svg.size() + 2.0 * BORDER;
    svg.rasterize_with_border(pixels_per_unit, BORDER, |pixmap, transform| {
        let mut draw = |offset, length, color| {
            let mut paint = Paint::default();
            paint.set_color(color);
            for line in create_corners(size, offset, length) {
                fill(pixmap, transform, line, &paint);
            }
        };

        // White corners right at the edge
        draw(0.0, 6.0, tiny_skia::Color::WHITE);
        // Black corners inside the white corners for contrast
        draw(1.0, 4.0, tiny_skia::Color::BLACK);
    })
}

/// Every corner consists of a horizontal and a vertical line.
fn create_corners(size: Vec2, offset_to_edge: f32, length: f32) -> impl Iterator<Item = Rect> {
    [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE]
        .into_iter()
        .flat_map(move |corner| {
            let direction = Vec2::ONE - 2.0 * corner;
            let start = corner * size + direction * offset_to_edge;
            [Vec2::new(length, 1.0), Vec2::new(1.0, length)]
                .map(|line| Rect::from_corners(start, start + direction * line))
        })
}

fn fill(pixmap: &mut Pixmap, transform: Transform, rect: Rect, paint: &Paint) {
    let rect = tiny_skia::Rect::from_ltrb(rect.min.x, rect.min.y, rect.max.x, rect.max.y);
    pixmap.fill_rect(rect.expect("Lines have a length"), paint, transform, None);
}
