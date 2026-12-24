use bevy_egui::egui::{self, Ui};

/// Creates a scroll area that's only as big as its content, until that doesn't fit on the screen anymore.
pub fn create_scroll_area(ui: &Ui) -> egui::ScrollArea {
    const WINDOW_BORDER: f32 = 20.0;
    let height = ui.ctx().content_rect().height() - WINDOW_BORDER;
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height) // Would be limited to the default size of the window otherwise
}
