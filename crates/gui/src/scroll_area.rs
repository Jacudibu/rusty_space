use bevy_egui::egui::{self, Align, Layout, Rect, Ui, UiBuilder, Vec2, vec2};

/// Creates a scroll area that's only as big as its content, until that doesn't fit on the screen anymore.
pub fn create_scroll_area(ui: &Ui) -> egui::ScrollArea {
    const WINDOW_BORDER: f32 = 20.0;
    let height = ui.ctx().content_rect().height() - WINDOW_BORDER;
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height) // Would be limited to the default size of the window otherwise
}

/// Only draws the rows which are visible right now, so it doesn't matter how many there are.
/// All the others are nothing but empty space, which keeps the size of the scroll bar right.
///
/// Everything inside a row is placed from left to right. There may be something else above and below the rows.
pub fn draw_visible_rows(ui: &mut Ui, amount: usize, draw_row: impl FnMut(&mut Ui, usize)) {
    // That's how high egui makes everything that's placed next to each other
    let row_height = ui.spacing().interact_size.y;
    draw_visible_rows_of_height(ui, row_height, amount, draw_row);
}

/// Same as [draw_visible_rows], for rows with more than one line.
pub fn draw_visible_rows_of_height(
    ui: &mut Ui,
    row_height: f32,
    amount: usize,
    mut draw_row: impl FnMut(&mut Ui, usize),
) {
    if amount == 0 {
        return;
    }

    let distance = row_height + ui.spacing().item_spacing.y;
    let total_height = distance * amount as f32 - ui.spacing().item_spacing.y;
    // Rows use the entire width of the window. It grows with the widest one we've seen, and doesn't shrink
    // afterwards, otherwise it would change its size all the time while scrolling.
    let (_, all_rows) = ui.allocate_space(vec2(ui.available_width(), total_height));

    // Negative numbers turn into 0
    let visible = ui.clip_rect().y_range();
    let first = ((visible.min - all_rows.top()) / distance).floor() as usize;
    let end = ((visible.max - all_rows.top()) / distance).ceil() as usize;
    for index in first..end.min(amount) {
        let position = all_rows.left_top() + vec2(0.0, distance * index as f32);
        let size = Vec2::new(all_rows.width(), row_height);
        let mut row = ui.new_child(
            UiBuilder::new()
                .id_salt(("row", index))
                .max_rect(Rect::from_min_size(position, size))
                .layout(Layout::left_to_right(Align::Center)),
        );
        draw_row(&mut row, index);
        ui.expand_to_include_x(row.min_rect().right());
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy_egui::egui::{Context, Pos2, RawInput, Window};
    use rstest::rstest;
    use std::ops::Range;

    const SCREEN: Vec2 = vec2(800.0, 1000.0);
    /// The default of egui
    const SPACING: f32 = 3.0;
    /// Between the top of one row and the next
    const DISTANCE: f32 = 18.0 + SPACING;

    /// Draws a window with a list in between two empty areas.
    ///
    /// # Returns
    /// All rows that have been drawn, and their positions.
    fn draw(
        context: &Context,
        amount: usize,
        [above, below]: [f32; 2],
        scroll_to: f32,
    ) -> Vec<(usize, f32)> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            ..Default::default()
        };
        let mut rows = Vec::new();
        let output = context.run_ui(input, |ui| {
            rows.clear();
            Window::new("List").title_bar(false).show(ui.ctx(), |ui| {
                let scroll_area = create_scroll_area(ui).vertical_scroll_offset(scroll_to);
                scroll_area.show(ui, |ui| {
                    ui.allocate_space(vec2(10.0, above));
                    draw_visible_rows(ui, amount, |ui, index| {
                        rows.push((index, ui.max_rect().top()));
                        ui.label(index.to_string());
                    });
                    ui.allocate_space(vec2(10.0, below));
                });
            });
        });
        output.drop_without_applying_deltas();
        rows
    }

    #[rstest]
    #[case::short(5, [0.0, 0.0], 0.0, 0..5)]
    #[case::empty(0, [0.0, 0.0], 0.0, 0..0)]
    #[case::beginning(40_000, [0.0, 0.0], 0.0, 0..47)]
    #[case::somewhere(40_000, [0.0, 0.0], SPACING + 1_000.0 * DISTANCE, 1_000..1_047)]
    #[case::end(40_000, [0.0, 100.0], SPACING + 39_958.0 * DISTANCE, 39_958..40_000)]
    #[case::below_something_else(40_000, [700.0, 0.0], 0.0, 0..14)]
    #[case::not_there_yet(40_000, [5_000.0, 0.0], 0.0, 0..0)]
    #[case::already_gone(5, [0.0, 5_000.0], 1_000.0, 0..0)]
    fn only_visible_rows_are_drawn(
        #[case] amount: usize,
        #[case] above_and_below: [f32; 2],
        #[case] scroll_to: f32,
        #[case] expected: Range<usize>,
    ) {
        let context = Context::default();
        let mut rows = Vec::new();
        // Windows need a moment until they know how big they are
        for _ in 0..5 {
            rows = draw(&context, amount, above_and_below, scroll_to);
            assert!(rows.len() < 50, "{}", rows.len());
        }

        let actual: Vec<_> = rows.iter().map(|(index, _)| *index).collect();
        assert_eq!(expected.collect::<Vec<_>>(), actual);
        for x in rows.windows(2) {
            assert_eq!(DISTANCE, x[1].1 - x[0].1);
        }
    }
}
