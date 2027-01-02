use crate::icons::Icon;
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::text::{LayoutJob, TextWrapping};
use bevy_egui::egui::{
    Align, Align2, Color32, CursorIcon, FontSelection, Galley, Layout, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, TextStyle, Ui, WidgetInfo, WidgetType, pos2, vec2,
};

pub const HULL_COLOR: Color32 = Color32::from_rgb(0x57, 0xb0, 0x57);
pub const SHIELD_COLOR: Color32 = Color32::from_rgb(0x8f, 0x7f, 0xe6);
pub const STORAGE_COLOR: Color32 = Color32::from_rgb(0x3d, 0xa5, 0xd9);

const SECTION_HEIGHT: f32 = 24.0;
const SECTION_PADDING: f32 = 8.0;
/// Enough for an arrow or an icon at the right side.
const MARKER_WIDTH: f32 = 16.0;
const BAR_HEIGHT: f32 = 5.0;
pub const ROW_HEIGHT: f32 = 22.0;
const ICON_SIZE: f32 = 16.0;

/// The most important thing to know about a section, without having to open it.
pub struct Value {
    text: String,
    kind: ValueKind,
}

#[derive(Copy, Clone, PartialEq)]
enum ValueKind {
    Normal,
    /// There's nothing going on.
    Weak,
    /// Somebody should have a look at it.
    Warning,
}

impl Value {
    pub fn normal(text: impl Into<String>) -> Self {
        Self::new(text, ValueKind::Normal)
    }

    pub fn weak(text: impl Into<String>) -> Self {
        Self::new(text, ValueKind::Weak)
    }

    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(text, ValueKind::Warning)
    }

    fn new(text: impl Into<String>, kind: ValueKind) -> Self {
        let text = text.into();
        Self { text, kind }
    }
}

/// Fills the entire width. Whatever belongs to the section is shown next to it after a click.
pub fn draw_section_button(ui: &mut Ui, label: &str, value: &Value, is_selected: bool) -> Response {
    let (rect, response) = allocate_button(ui, label, is_selected);
    let visuals = ui.style().interact_selectable(&response, is_selected);
    let painter = ui.painter();
    painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);

    let color = match value.kind {
        ValueKind::Weak if !is_selected => visuals.text_color().gamma_multiply(0.75),
        ValueKind::Warning => WARNING_COLOR,
        _ => visuals.text_color(),
    };
    let inner = rect.shrink2(vec2(SECTION_PADDING, 0.0));
    let value_rect = inner.with_max_x(inner.right() - MARKER_WIDTH);
    let is_shortened = paint_label_and_value(
        ui,
        value_rect,
        (label, visuals.text_color()),
        (&value.text, color),
    );

    let tip = inner.right_center();
    let corners = [-4.0, 0.0, 4.0].map(|y: f32| tip + vec2(-y.abs(), y));
    let stroke = Stroke::new(1.5, visuals.text_color());
    painter.add(Shape::line(corners.to_vec(), stroke));
    match is_shortened {
        true => response.on_hover_text(format!("{label}: {}", value.text)),
        false => response,
    }
}

/// Unlike with [draw_section_button], everything that belongs to it is supposed to show up right below.
pub fn draw_expandable_title(
    ui: &mut Ui,
    label: &str,
    value: &str,
    icon: Icon,
    is_open: bool,
) -> Response {
    let (rect, response) = allocate_button(ui, label, is_open);
    let visuals = ui.style().interact(&response);
    if response.hovered() {
        (ui.painter()).rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }

    let color = visuals.text_color();
    let inner = rect.shrink2(vec2(SECTION_PADDING, 0.0));
    let center = pos2(inner.left() + 3.0, inner.center().y);
    paint_triangle(ui, center, is_open, color);

    let label_rect = inner.with_min_x(inner.left() + 14.0);
    let value_rect = inner.with_max_x(inner.right() - MARKER_WIDTH - 4.0);
    paint_text(ui, label_rect, Align::Min, label, color);
    paint_text(ui, value_rect, Align::Max, value, color);
    let center = pos2(inner.right() - MARKER_WIDTH / 2.0, inner.center().y);
    let icon = Icon {
        color: ui.visuals().text_color(),
        ..icon
    };
    icon.draw(ui.painter(), center, ICON_SIZE);
    response
}

/// It tells whether there's more to see below.
pub fn paint_triangle(ui: &Ui, center: Pos2, is_open: bool, color: Color32) {
    let corners = match is_open {
        true => [vec2(-4.0, -3.0), vec2(4.0, -3.0), vec2(0.0, 4.0)],
        false => [vec2(-3.0, -4.0), vec2(4.0, 0.0), vec2(-3.0, 4.0)],
    };
    let triangle = corners.map(|x| center + x).to_vec();
    ui.painter()
        .add(Shape::convex_polygon(triangle, color, Stroke::NONE));
}

fn allocate_button(ui: &mut Ui, label: &str, is_selected: bool) -> (Rect, Response) {
    let size = vec2(ui.available_width(), SECTION_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Button, ui.is_enabled(), is_selected, label)
    });
    (rect, response)
}

/// A headline, with something else at the right side of the same line.
pub fn draw_title(ui: &mut Ui, title: &str, draw_buttons: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.heading(title);
        ui.with_layout(Layout::right_to_left(Align::Center), draw_buttons);
    });
}

/// What it is at the left side, and how much there is at the right side.
pub fn draw_labeled_value(ui: &mut Ui, label: &str, value: &Value) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let visuals = ui.visuals();
    let color = match value.kind {
        ValueKind::Normal => visuals.text_color(),
        ValueKind::Weak => weak_color(ui),
        ValueKind::Warning => WARNING_COLOR,
    };
    let label_color = visuals.text_color();
    if paint_label_and_value(ui, rect, (label, label_color), (&value.text, color)) {
        response.on_hover_text(format!("{label}: {}", value.text));
    }
}

/// Players choose the names of ships and fleets, so there might not be enough space for everything.
/// The longer one of both gets shortened in this case.
///
/// # Returns
/// Whether anything is missing.
fn paint_label_and_value(
    ui: &Ui,
    rect: Rect,
    (label, label_color): (&str, Color32),
    (value, value_color): (&str, Color32),
) -> bool {
    const DISTANCE: f32 = 8.0;
    let font = FontSelection::from(TextStyle::Body).resolve(ui.style());
    let layout = |text: &str, color, max_width| {
        let mut job = LayoutJob::simple_singleline(text.to_string(), font.clone(), color);
        job.wrap = TextWrapping::truncate_at_width(max_width);
        ui.painter().layout_job(job)
    };
    let width = (rect.width() - DISTANCE).max(0.0);
    let [label_width, value_width] =
        [label, value].map(|x| layout(x, label_color, f32::INFINITY).size().x);
    let label = layout(label, label_color, width - value_width.min(width / 2.0));
    let value = layout(value, value_color, width - label_width.min(width / 2.0));

    let is_shortened = label.elided || value.elided;
    let top = |galley: &Galley| rect.center().y - galley.size().y / 2.0;
    let label_position = pos2(rect.left(), top(&label));
    let value_position = pos2(rect.right() - value.size().x, top(&value));
    ui.painter().galley(label_position, label, label_color);
    ui.painter().galley(value_position, value, value_color);
    is_shortened
}

/// Goods that are used up all the time, and how long they are still going to last.
pub struct Supply<'a> {
    pub icon: Icon,
    pub name: &'a str,
    /// How much of it is needed every minute.
    pub rate: u32,
    pub time: &'a str,
    /// Somebody should bring more of it.
    pub is_empty: bool,
    /// How full the storage is, from 0 to 1.
    pub progress: f32,
}

pub fn draw_supply(ui: &mut Ui, supply: Supply) -> Response {
    const HEIGHT: f32 = 28.0;
    const TIME_WIDTH: f32 = 72.0;
    const RATE_WIDTH: f32 = 70.0;
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());

    let color = ui.visuals().text_color();
    let icon_center = rect.left_center() + vec2(ICON_SIZE / 2.0, 0.0);
    supply.icon.draw(ui.painter(), icon_center, ICON_SIZE);
    let name_rect = rect.with_min_x(rect.left() + ICON_SIZE + 6.0);
    paint_text(ui, name_rect, Align::Min, supply.name, color);

    let time_rect = rect.with_min_x(rect.right() - TIME_WIDTH);
    let rate_rect = rect.with_max_x(time_rect.left() - 8.0);
    let rate_rect = rate_rect.with_min_x(rate_rect.right() - RATE_WIDTH);
    let rate = format!("{} / min", supply.rate);
    paint_text(ui, rate_rect, Align::Max, &rate, color);

    let bar_top = rect.bottom() - BAR_HEIGHT - 2.0;
    let time_color = match supply.is_empty {
        true => WARNING_COLOR,
        false => color,
    };
    let text_rect = time_rect.with_max_y(bar_top);
    paint_text(ui, text_rect, Align::Max, supply.time, time_color);
    let bar = Rect::from_min_size(
        pos2(time_rect.left(), bar_top),
        vec2(TIME_WIDTH, BAR_HEIGHT),
    );
    paint_bar(ui, bar, supply.progress, STORAGE_COLOR);
    response
}

/// Takes up the entire width, and looks like there's something missing.
pub fn draw_empty_slot(ui: &mut Ui, label: &str) -> Response {
    const HEIGHT: f32 = 32.0;
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));

    let visuals = ui.style().interact(&response);
    if response.hovered() {
        (ui.painter()).rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    let edge = rect.shrink(0.5);
    let corners = [
        edge.left_top(),
        edge.right_top(),
        edge.right_bottom(),
        edge.left_bottom(),
        edge.left_top(),
    ];
    let stroke = Stroke::new(1.0, weak_color(ui));
    (ui.painter()).extend(Shape::dashed_line(&corners, stroke, 4.0, 4.0));
    let text_rect = rect.shrink2(vec2(SECTION_PADDING, 0.0));
    paint_text(ui, text_rect, Align::Min, label, visuals.text_color());
    response
}

/// Anything from 0 (empty) to 1 (full).
pub fn draw_bar(ui: &mut Ui, progress: f32, color: Color32) -> Response {
    let size = vec2(ui.available_width(), BAR_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_bar(ui, rect, progress, color);
    response
}

fn paint_bar(ui: &Ui, rect: Rect, progress: f32, color: Color32) {
    let painter = ui.painter();
    let radius = BAR_HEIGHT / 2.0;
    painter.rect_filled(rect, radius, ui.visuals().widgets.inactive.weak_bg_fill);
    let width = rect.width() * progress.clamp(0.0, 1.0);
    if width >= 1.0 {
        let filled = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        painter.rect_filled(filled, radius, color);
    }
}

/// Everything that fits into a table.
pub enum Cell<'a> {
    Title(&'a str),
    Text(String),
    Weak(String),
    Warning(String),
    Colored(String, Color32),
    /// Players have chosen this, so it might be too long. It starts a bit further to the right.
    Name(&'a str, f32),
    Item(Icon, &'a str),
    Bar(f32),
}

/// Its width, and at which side the text starts.
pub type Column = (f32, Align);

/// All columns always have the same width, so nothing moves around while the numbers are changing.
pub fn draw_row<const N: usize>(ui: &mut Ui, columns: &[Column; N], cells: [Cell; N]) -> Response {
    let width = columns.iter().map(|(width, _)| width).sum();
    let (row, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
    let line = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter().hline(row.x_range(), row.bottom(), line);
    paint_cells(ui, row, columns, cells, None);
    response
}

/// Same as [draw_row], but it reacts to clicks. The label is for everyone who can't see it.
pub fn draw_clickable_row<const N: usize>(
    ui: &mut Ui,
    columns: &[Column; N],
    cells: [Cell; N],
    (label, is_selected): (&str, bool),
) -> Response {
    let width = columns.iter().map(|(width, _)| width).sum();
    let (row, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Button, ui.is_enabled(), is_selected, label)
    });
    let visuals = ui.visuals();
    let radius = visuals.widgets.hovered.corner_radius;
    let text_color = is_selected.then(|| visuals.strong_text_color());
    if is_selected {
        (ui.painter()).rect_filled(row, radius, visuals.selection.bg_fill);
    } else if response.hovered() {
        (ui.painter()).rect_filled(row, radius, visuals.widgets.hovered.weak_bg_fill);
    }
    paint_cells(ui, row, columns, cells, text_color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn paint_cells<const N: usize>(
    ui: &Ui,
    row: Rect,
    columns: &[Column; N],
    cells: [Cell; N],
    text_color: Option<Color32>,
) {
    let text_color = text_color.unwrap_or(ui.visuals().text_color());
    let mut left = row.left();
    for ((width, align), cell) in columns.iter().zip(cells) {
        let cell_rect = Rect::from_min_size(pos2(left, row.top()), vec2(*width, row.height()));
        let rect = cell_rect.shrink2(vec2(4.0, 0.0));
        left += width;
        match cell {
            Cell::Title(text) => paint_text(ui, rect, *align, text, weak_color(ui)),
            Cell::Text(text) => paint_text(ui, rect, *align, &text, text_color),
            Cell::Weak(text) => paint_text(ui, rect, *align, &text, weak_color(ui)),
            Cell::Warning(text) => paint_text(ui, rect, *align, &text, WARNING_COLOR),
            Cell::Colored(text, color) => paint_text(ui, rect, *align, &text, color),
            Cell::Name(name, indent) => {
                let rect = rect.with_min_x(rect.left() + indent);
                paint_label_and_value(ui, rect, (name, text_color), ("", text_color));
            }
            Cell::Item(icon, name) => {
                let center = rect.left_center() + vec2(ICON_SIZE / 2.0, 0.0);
                icon.draw(ui.painter(), center, ICON_SIZE);
                let rect = rect.with_min_x(rect.left() + ICON_SIZE + 5.0);
                paint_text(ui, rect, Align::Min, name, text_color);
            }
            Cell::Bar(progress) => {
                let size = vec2(rect.width(), BAR_HEIGHT);
                let rect = Rect::from_center_size(rect.center(), size);
                paint_bar(ui, rect, progress, STORAGE_COLOR);
            }
        }
    }
}

/// The one of egui is hard to read on top of a button.
pub fn weak_color(ui: &Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.7)
}

fn paint_text(ui: &Ui, rect: Rect, align: Align, text: &str, color: Color32) {
    let painter: &Painter = ui.painter();
    let font = FontSelection::from(TextStyle::Body).resolve(ui.style());
    let (anchor, position) = match align {
        Align::Min => (Align2::LEFT_CENTER, rect.left_center()),
        Align::Center => (Align2::CENTER_CENTER, rect.center()),
        Align::Max => (Align2::RIGHT_CENTER, rect.right_center()),
    };
    painter.text(position, anchor, text, font, color);
}

/// Nobody cares about the exact amount once there are more than ten thousand of them.
/// It's never more than what's actually there.
pub fn shorten(number: u32) -> String {
    let (unit, suffix) = match number {
        0..1_000 => return number.to_string(),
        1_000..10_000 => return format!("{},{:03}", number / 1_000, number % 1_000),
        10_000..1_000_000 => (1_000, "k"),
        1_000_000..1_000_000_000 => (1_000_000, "M"),
        1_000_000_000.. => (1_000_000_000, "B"),
    };
    let whole = number / unit;
    let fraction = f64::from(number % unit) / f64::from(unit);
    match whole {
        0..10 => format!("{whole}.{:02}{suffix}", (fraction * 100.0) as u32),
        10..100 => format!("{whole}.{}{suffix}", (fraction * 10.0) as u32),
        _ => format!("{whole}{suffix}"),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy_egui::egui::{Context, RawInput};
    use rstest::rstest;

    /// The label is at the left side, and the value is at the right side.
    #[rstest]
    #[case::enough_space("Stats", "Miner (v1)", [false, false])]
    #[case::long_value("Stats", "The best ship within the entire galaxy (v1)", [false, true])]
    #[case::long_label("The best ship within the entire galaxy", "1:23", [true, false])]
    #[case::both(
        "The best ship within the entire galaxy",
        "For the best fleet within the entire galaxy",
        [true, true]
    )]
    fn labels_and_values_never_overlap(
        #[case] label: &str,
        #[case] value: &str,
        #[case] expected: [bool; 2],
    ) {
        let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 20.0));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0))),
            ..Default::default()
        };
        let mut is_shortened = false;
        let output = Context::default().run_ui(input, |ui| {
            let color = Color32::WHITE;
            is_shortened = paint_label_and_value(ui, area, (label, color), (value, color));
        });
        let texts = output.shapes.iter().filter_map(|x| match &x.shape {
            Shape::Text(text) => Some((text.galley.elided, text.visual_bounding_rect())),
            _ => None,
        });
        let texts: Vec<_> = texts.collect();
        output.drop_without_applying_deltas();

        let [(label_elided, label), (value_elided, value)] = texts[..] else {
            panic!("{texts:?}");
        };
        assert_eq!(expected, [label_elided, value_elided]);
        assert_eq!(expected.contains(&true), is_shortened);
        assert!(area.left() - 1.0 <= label.left() && value.right() <= area.right() + 1.0);
        assert!(label.right() < value.left(), "{label} {value}");
    }

    #[rstest]
    #[case(0, "0")]
    #[case(999, "999")]
    #[case(1_000, "1,000")]
    #[case(9_999, "9,999")]
    #[case(10_000, "10.0k")]
    #[case(43_299, "43.2k")]
    #[case(335_999, "335k")]
    #[case(999_999, "999k")]
    #[case(1_000_000, "1.00M")]
    #[case(1_029_999, "1.02M")]
    #[case(17_900_000, "17.9M")]
    #[case(u32::MAX, "4.29B")]
    fn large_numbers_are_shortened(#[case] number: u32, #[case] expected: &str) {
        assert_eq!(expected, shorten(number));
    }
}
