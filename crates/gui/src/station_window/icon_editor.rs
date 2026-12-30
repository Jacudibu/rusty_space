use crate::icons::{Icon, UiIcons};
use bevy::math::Vec2;
use bevy_egui::egui::{
    self, Align, Button, Color32, CursorIcon, Image, Key, Layout, Rect, Sense, Shape, Stroke, Ui,
    UiBuilder,
};
use common::components::{IconImage, IconPicture, IconSign, StationIcon, StationOutline, SubIcon};
use game_data::ItemManifest;

/// The size of the hexagon in which players move their icons around.
const CANVAS_SIZE: f32 = 240.0;
/// How large they look like on the map with different zoom levels.
const PREVIEW_SIZES: [f32; 3] = [64.0, 32.0, 20.0];
/// The size of a station inside its sector, including the space around the hexagon.
const STATION_SIZE: f32 = 32.0;
const HINT_HEIGHT: f32 = 32.0;
const COLUMN_DISTANCE: f32 = 12.0;
const PALETTE_WIDTH: f32 = 480.0;
const PALETTE_ICON_SIZE: f32 = 20.0;
/// How far away from a corner somebody is still able to grab it, in pixels.
const HANDLE_SIZE: f32 = 8.0;

/// Icons which are almost in the center are most likely supposed to be there.
const SNAP_DISTANCE: f32 = 0.6;
/// How far outside a sub-icon has to be before it's removed. At that point, it wouldn't touch the station anymore.
const REMOVE_DISTANCE: f32 = 2.0;
/// Where new sub-icons show up, unless there's already something else.
const SPOTS: [Vec2; 6] = [
    Vec2::new(4.8, 8.5),
    Vec2::new(-4.8, -8.5),
    Vec2::new(-4.8, 8.5),
    Vec2::new(4.8, -8.5),
    Vec2::new(9.8, 0.0),
    Vec2::new(-9.8, 0.0),
];

const LEAVING_OPACITY: f32 = 0.5;

/// All four directions in which a square is able to grow.
const CORNERS: [Vec2; 4] = [
    Vec2::new(-1.0, 1.0),
    Vec2::new(1.0, 1.0),
    Vec2::new(-1.0, -1.0),
    Vec2::new(1.0, -1.0),
];

/// Lets players change what a station looks like. Doesn't contain the icon itself, only what they are doing with it.
#[derive(Default)]
pub struct IconEditor {
    pub is_open: bool,
    tab: Tab,
    selected: Option<Part>,
    action: Option<Action>,
    /// Whether the selected icon is far enough outside that it's gone after letting go of it.
    is_leaving: bool,
}

#[derive(Copy, Clone, Default, PartialEq)]
enum Tab {
    #[default]
    Main,
    SubIcons,
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Part {
    Main,
    /// Its position within the list
    SubIcon(usize),
}

/// What happens while the mouse button is held down.
enum Action {
    /// The icon stays at the same place relative to the mouse.
    Move { offset: Vec2 },
    /// The opposite corner stays where it is.
    Resize {
        opposite_corner: Vec2,
        direction: Vec2,
        start: Vec2,
        size: f32,
    },
}

/// Everything that's needed to draw an icon.
#[derive(Copy, Clone)]
pub struct IconStyle<'a> {
    pub icons: &'a UiIcons,
    /// Whatever the icon is glued onto, in the right color.
    pub background: Icon,
    /// Planets look a bit different, but their icons work the same way.
    pub is_planet: bool,
    /// What the main icon is going to be as long as nobody has decided about it.
    pub automatic_image: IconImage,
}

impl IconEditor {
    /// Returns whether the player is done.
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        style: IconStyle,
        items: &ItemManifest,
        icon: &mut StationIcon,
    ) -> bool {
        let mut is_done = false;
        // Everything that's drawn on top of it catches its own clicks
        let background = UiBuilder::new().sense(Sense::click());
        let background = ui.scope_builder(background, |ui| {
            let spacing = 2.0 * ui.spacing().item_spacing.x;
            ui.set_width(CANVAS_SIZE + COLUMN_DISTANCE + PALETTE_WIDTH + spacing);
            ui.horizontal(|ui| {
                ui.heading(if style.is_planet {
                    "Planet Icon"
                } else {
                    "Station Icon"
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    is_done |= super::draw_close_button(ui);
                });
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(CANVAS_SIZE);
                    self.draw_canvas(ui, style, icon);
                    // Some of them need a second line, and nothing should move because of that
                    ui.allocate_ui(egui::vec2(CANVAS_SIZE, HINT_HEIGHT), |ui| {
                        ui.set_min_height(HINT_HEIGHT);
                        ui.label(self.hint());
                    });
                    ui.horizontal(|ui| {
                        for size in PREVIEW_SIZES {
                            draw_station_icon(ui, style, icon, size);
                        }
                    });
                });
                ui.add_space(COLUMN_DISTANCE);
                ui.vertical(|ui| {
                    ui.set_width(PALETTE_WIDTH);
                    self.draw_palette(ui, style, items, icon);
                });
            });
            ui.separator();
            is_done |= ui.button("Done").clicked();
        });
        if background.response.clicked() {
            self.selected = None;
        }
        self.move_with_keys(ui, icon);
        is_done
    }

    fn hint(&self) -> &'static str {
        match self.selected {
            _ if self.is_leaving => "Let go to remove it",
            Some(Part::SubIcon(_)) => "Drag a corner to resize it, or drag it out to remove it",
            _ => "Drag icons to move them",
        }
    }

    fn draw_canvas(&mut self, ui: &mut Ui, style: IconStyle, icon: &mut StationIcon) {
        let size = egui::Vec2::splat(CANVAS_SIZE);
        let (rect, response) = ui.allocate_exact_size(size, Sense::drag());
        let canvas = Canvas { rect };
        let handle_size = HANDLE_SIZE / canvas.scale();

        if let Some(pointer) = response.interact_pointer_pos() {
            let pointer = canvas.to_station(pointer);
            if response.drag_started() {
                self.press(icon, pointer, handle_size);
            }
            self.drag_to(icon, pointer);
        }
        if response.drag_stopped() {
            self.release(icon);
        }
        if let Some(pointer) = response.hover_pos()
            && let Some(cursor) = self.cursor(icon, canvas.to_station(pointer), handle_size)
        {
            ui.set_cursor_icon(cursor);
        }

        canvas.draw(ui, style, icon, self.selected.filter(|_| self.is_leaving));
        let Some((position, size)) = self.selected.and_then(|x| square_of(icon, x)) else {
            return;
        };
        let color = if self.is_leaving {
            super::DECREASE_COLOR
        } else {
            Color32::WHITE
        };
        let square = canvas.square(position, size);
        let corners = [
            square.left_top(),
            square.right_top(),
            square.right_bottom(),
            square.left_bottom(),
            square.left_top(),
        ];
        let stroke = Stroke::new(1.5, color);
        ui.painter()
            .extend(Shape::dashed_line(&corners, stroke, 5.0, 3.0));
        if matches!(self.selected, Some(Part::SubIcon(_))) && !self.is_leaving {
            for corner in &corners[..4] {
                let handle = Rect::from_center_size(*corner, egui::Vec2::splat(HANDLE_SIZE));
                ui.painter().rect_filled(handle, 1.0, color);
            }
        }
    }

    fn cursor(&self, icon: &StationIcon, pointer: Vec2, handle_size: f32) -> Option<CursorIcon> {
        let direction = match &self.action {
            Some(Action::Move { .. }) => return Some(CursorIcon::Grabbing),
            Some(Action::Resize { direction, .. }) => Some(*direction),
            None => self.find_corner(icon, pointer, handle_size),
        };
        match direction {
            Some(direction) if direction.x == direction.y => Some(CursorIcon::ResizeNeSw),
            Some(_) => Some(CursorIcon::ResizeNwSe),
            None => find_part(icon, pointer).map(|_| CursorIcon::Grab),
        }
    }

    /// Only sub-icons have any corners to grab.
    fn find_corner(&self, icon: &StationIcon, pointer: Vec2, handle_size: f32) -> Option<Vec2> {
        let selected = self.selected.filter(|x| *x != Part::Main)?;
        let (position, size) = square_of(icon, selected)?;
        CORNERS.into_iter().find(|direction| {
            let distance = pointer - (position + *direction * size / 2.0);
            distance.abs().max_element() <= handle_size
        })
    }

    fn press(&mut self, icon: &StationIcon, pointer: Vec2, handle_size: f32) {
        if let Some(direction) = self.find_corner(icon, pointer, handle_size)
            && let Some((position, size)) = self.selected.and_then(|x| square_of(icon, x))
        {
            self.action = Some(Action::Resize {
                opposite_corner: position - direction * size / 2.0,
                direction,
                start: pointer,
                size,
            });
            return;
        }

        self.selected = find_part(icon, pointer);
        let Some(part) = self.selected else {
            return;
        };
        self.tab = match part {
            Part::Main => Tab::Main,
            Part::SubIcon(_) => Tab::SubIcons,
        };
        self.action = square_of(icon, part).map(|(position, _)| Action::Move {
            offset: position - pointer,
        });
    }

    fn drag_to(&mut self, icon: &mut StationIcon, pointer: Vec2) {
        let Some(selected) = self.selected else {
            return;
        };
        match &self.action {
            Some(Action::Move { offset }) => {
                let position = pointer + *offset;
                self.is_leaving = match selected {
                    Part::Main => false,
                    Part::SubIcon(_) => square_of(icon, selected).is_some_and(|(_, size)| {
                        StationOutline::distance_to(position) > size / 2.0 + REMOVE_DISTANCE
                    }),
                };
                move_to(icon, selected, position);
            }
            Some(Action::Resize {
                opposite_corner,
                direction,
                start,
                size,
            }) => {
                let Part::SubIcon(index) = selected else {
                    return;
                };
                let growth = ((pointer - *start) * *direction).element_sum() / 2.0;
                let largest = StationOutline::largest_size(*opposite_corner, *direction);
                if let Some(sub_icon) = icon.sub_icons.get_mut(index) {
                    let size = (size + growth).min(largest).max(SubIcon::MIN_SIZE);
                    let position = *opposite_corner + *direction * size / 2.0;
                    sub_icon.size = size;
                    sub_icon.position = StationOutline::move_inside(position, size);
                }
            }
            None => {}
        }
    }

    fn release(&mut self, icon: &mut StationIcon) {
        if self.is_leaving
            && let Some(Part::SubIcon(index)) = self.selected
            && index < icon.sub_icons.len()
        {
            icon.sub_icons.remove(index);
            self.selected = None;
        }
        self.is_leaving = false;
        self.action = None;
    }

    fn move_with_keys(&self, ui: &Ui, icon: &mut StationIcon) {
        let Some(selected) = self.selected.filter(|_| self.action.is_none()) else {
            return;
        };
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let keys = [
            (Key::ArrowLeft, Vec2::NEG_X),
            (Key::ArrowRight, Vec2::X),
            (Key::ArrowUp, Vec2::Y),
            (Key::ArrowDown, Vec2::NEG_Y),
        ];
        for (key, direction) in keys {
            if ui.input(|x| x.key_pressed(key))
                && let Some((position, _)) = square_of(icon, selected)
            {
                move_to(icon, selected, position + direction);
            }
        }
    }

    fn draw_palette(
        &mut self,
        ui: &mut Ui,
        style: IconStyle,
        items: &ItemManifest,
        icon: &mut StationIcon,
    ) {
        ui.horizontal(|ui| {
            let amount = icon.sub_icons.len();
            let sub_icons = format!("Sub-Icons ({amount} of {})", StationIcon::MAX_SUB_ICONS);
            for (tab, text) in [
                (Tab::Main, "Main Icon".to_string()),
                (Tab::SubIcons, sub_icons),
            ] {
                if ui
                    .add(Button::new(text).selected(self.tab == tab))
                    .clicked()
                {
                    self.tab = tab;
                    self.selected = None;
                }
            }
        });

        let mut goods: Vec<_> = items
            .iter()
            .map(|(id, item)| (IconImage::Item(*id), item.name.as_str()))
            .collect();
        goods.sort_by_key(|(_, name)| *name);
        let pictures = IconPicture::ALL.map(|x| (IconImage::Picture(x), x.name()));
        let signs = IconSign::ALL.map(|x| (IconImage::Sign(x), x.name()));

        // Nothing should move when somebody switches to the other tab
        let automatic = Button::new(if style.is_planet {
            "Automatic: whatever the colony sells"
        } else {
            "Automatic: whatever the station sells"
        });
        let automatic = automatic.selected(icon.main_image.is_none());
        if ui.add_visible(self.tab == Tab::Main, automatic).clicked() {
            icon.main_image = None;
        }
        let groups = [
            ("Goods", goods.as_slice()),
            ("Signs", signs.as_slice()),
            ("Everything Else", pictures.as_slice()),
        ];
        for (title, images) in groups {
            ui.label(title);
            let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
            ui.allocate_ui_with_layout(egui::vec2(PALETTE_WIDTH, 0.0), layout, |ui| {
                for (image, name) in images {
                    self.draw_choice(ui, style, icon, *image, name);
                }
            });
        }
    }

    fn draw_choice(
        &mut self,
        ui: &mut Ui,
        style: IconStyle,
        icon: &mut StationIcon,
        image: IconImage,
        name: &str,
    ) {
        let is_enabled = self.tab == Tab::Main || icon.sub_icons.len() < StationIcon::MAX_SUB_ICONS;
        let is_selected = self.tab == Tab::Main && icon.main_image == Some(image);
        let picture = Image::from(style.icons.get_image(&image));
        let picture = picture.fit_to_exact_size(egui::Vec2::splat(PALETTE_ICON_SIZE));
        let button = Button::image(picture).selected(is_selected);
        if !ui
            .add_enabled(is_enabled, button)
            .on_hover_text(name)
            .clicked()
        {
            return;
        }
        match self.tab {
            Tab::Main => {
                icon.main_image = Some(image);
                self.selected = Some(Part::Main);
            }
            Tab::SubIcons => {
                self.selected = Some(Part::SubIcon(icon.sub_icons.len()));
                icon.sub_icons.push(SubIcon {
                    image,
                    position: find_free_spot(icon),
                    size: SubIcon::DEFAULT_SIZE,
                });
            }
        }
    }
}

fn find_free_spot(icon: &StationIcon) -> Vec2 {
    let is_free = |spot: &Vec2| {
        let mut sub_icons = icon.sub_icons.iter();
        sub_icons.all(|x| x.position.distance(*spot) > 5.0)
    };
    SPOTS.into_iter().find(is_free).unwrap_or(Vec2::ZERO)
}

/// Its center and size.
fn square_of(icon: &StationIcon, part: Part) -> Option<(Vec2, f32)> {
    match part {
        Part::Main => Some((icon.main_position, StationIcon::MAIN_SIZE)),
        Part::SubIcon(index) => icon.sub_icons.get(index).map(|x| (x.position, x.size)),
    }
}

/// Starts with whatever is drawn on top of everything else.
fn find_part(icon: &StationIcon, point: Vec2) -> Option<Part> {
    let sub_icons = (0..icon.sub_icons.len()).rev().map(Part::SubIcon);
    sub_icons.chain([Part::Main]).find(|part| {
        square_of(icon, *part)
            .is_some_and(|(position, size)| (point - position).abs().max_element() <= size / 2.0)
    })
}

fn move_to(icon: &mut StationIcon, part: Part, position: Vec2) {
    let Some((_, size)) = square_of(icon, part) else {
        return;
    };
    let snap = |x: f32| if x.abs() < SNAP_DISTANCE { 0.0 } else { x };
    let position = Vec2::new(snap(position.x), snap(position.y));
    let position = StationOutline::move_inside(position, size);
    match part {
        Part::Main => icon.main_position = position,
        Part::SubIcon(index) => icon.sub_icons[index].position = position,
    }
}

/// The part of the screen in which a station is drawn.
struct Canvas {
    rect: Rect,
}

impl Canvas {
    /// How many pixels there are for each unit of the station.
    fn scale(&self) -> f32 {
        self.rect.width() / STATION_SIZE
    }

    /// Up is the other way around on the screen.
    fn to_station(&self, position: egui::Pos2) -> Vec2 {
        let position = (position - self.rect.center()) / self.scale();
        Vec2::new(position.x, -position.y)
    }

    fn square(&self, position: Vec2, size: f32) -> Rect {
        let position = egui::vec2(position.x, -position.y) * self.scale();
        let size = egui::Vec2::splat(size * self.scale());
        Rect::from_center_size(self.rect.center() + position, size)
    }

    /// The part that's leaving is about to be removed, so it's already half gone.
    fn draw(&self, ui: &Ui, style: IconStyle, icon: &StationIcon, leaving: Option<Part>) {
        Image::from(style.background).paint_at(ui, self.rect);

        let main_image = icon.main_image.unwrap_or(style.automatic_image);
        let sub_icons = icon.sub_icons.iter().enumerate();
        let sub_icons = sub_icons.map(|(index, x)| (Part::SubIcon(index), x.image));
        for (part, image) in [(Part::Main, main_image)].into_iter().chain(sub_icons) {
            let Some((position, size)) = square_of(icon, part) else {
                continue;
            };
            let mut image = Image::from(style.icons.get_image(&image));
            if leaving == Some(part) {
                image = image.tint(Color32::WHITE.gamma_multiply(LEAVING_OPACITY));
            }
            image.paint_at(ui, self.square(position, size));
        }
    }
}

/// Shows what a station is going to look like on the map.
pub fn draw_station_icon(ui: &mut Ui, style: IconStyle, icon: &StationIcon, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
    Canvas { rect }.draw(ui, style, icon, None);
}

#[cfg(test)]
mod test {
    use super::*;

    const HANDLE: f32 = 1.0;

    fn create_icon() -> StationIcon {
        let sub_icon = SubIcon {
            image: IconImage::Sign(IconSign::Star),
            position: Vec2::new(4.8, 8.5),
            size: SubIcon::DEFAULT_SIZE,
        };
        StationIcon {
            sub_icons: vec![sub_icon],
            ..Default::default()
        }
    }

    fn drag(editor: &mut IconEditor, icon: &mut StationIcon, from: Vec2, to: Vec2) {
        editor.press(icon, from, HANDLE);
        editor.drag_to(icon, to);
        editor.release(icon);
        assert!(StationOutline::contains(
            icon.main_position,
            StationIcon::MAIN_SIZE
        ));
        for sub_icon in &icon.sub_icons {
            assert!(StationOutline::contains(sub_icon.position, sub_icon.size));
        }
    }

    #[test]
    fn icons_can_be_moved() {
        let mut editor = IconEditor::default();
        let mut icon = create_icon();
        drag(
            &mut editor,
            &mut icon,
            Vec2::new(5.8, 7.5),
            Vec2::new(1.4, 7.0),
        );
        assert_eq!(Vec2::new(0.0, 8.0), icon.sub_icons[0].position);
        assert!(editor.selected == Some(Part::SubIcon(0)));
        assert!(editor.tab == Tab::SubIcons);

        drag(&mut editor, &mut icon, Vec2::ZERO, Vec2::new(3.0, -100.0));
        assert!(icon.main_position.y < -4.0);
        assert!(editor.selected == Some(Part::Main));
        assert!(editor.tab == Tab::Main);
        assert_eq!(1, icon.sub_icons.len());
    }

    /// The first click selects it, and there's nothing to grab before that.
    #[test]
    fn sub_icons_can_be_resized() {
        let mut editor = IconEditor::default();
        let mut icon = create_icon();
        icon.sub_icons[0].position = Vec2::new(0.0, 5.0);
        let corner = Vec2::new(3.2, 1.8);
        editor.press(&icon, Vec2::new(0.0, 5.0), HANDLE);
        editor.release(&mut icon);

        drag(
            &mut editor,
            &mut icon,
            corner,
            corner + Vec2::new(1.0, -1.0),
        );
        let sub_icon = icon.sub_icons[0];
        assert!((sub_icon.size - 7.4).abs() < 0.01);
        assert!(sub_icon.position.distance(Vec2::new(0.5, 4.5)) < 0.01);

        // There's a limit for everything
        let corner = Vec2::new(4.2, 0.8);
        drag(&mut editor, &mut icon, corner, Vec2::new(-20.0, 20.0));
        assert_eq!(SubIcon::MIN_SIZE, icon.sub_icons[0].size);
        let corner = icon.sub_icons[0].position + Vec2::new(2.0, -2.0);
        drag(&mut editor, &mut icon, corner, Vec2::new(90.0, -90.0));
        assert!(icon.sub_icons[0].size > 7.0);
        assert!(icon.sub_icons[0].size <= SubIcon::MAX_SIZE);
    }

    #[test]
    fn sub_icons_disappear_far_outside() {
        let mut editor = IconEditor::default();
        let mut icon = create_icon();
        let start = icon.sub_icons[0].position;
        drag(&mut editor, &mut icon, start, Vec2::new(0.0, 16.0));
        assert_eq!(1, icon.sub_icons.len(), "That's not far enough");

        let start = icon.sub_icons[0].position;
        editor.press(&icon, start, HANDLE);
        editor.drag_to(&mut icon, Vec2::new(0.0, 30.0));
        assert_eq!("Let go to remove it", editor.hint());
        editor.release(&mut icon);
        assert!(icon.sub_icons.is_empty());
        assert!(editor.selected.is_none());
        assert!(editor.tab == Tab::SubIcons);
    }

    #[test]
    fn empty_space_deselects_without_changing_the_tab() {
        let mut editor = IconEditor::default();
        let mut icon = create_icon();
        let start = icon.sub_icons[0].position;
        editor.press(&icon, start, HANDLE);
        editor.release(&mut icon);
        editor.press(&icon, Vec2::new(-12.0, 0.0), HANDLE);
        editor.release(&mut icon);
        assert!(editor.selected.is_none());
        assert!(editor.tab == Tab::SubIcons);
    }

    #[test]
    fn new_sub_icons_have_a_spot_of_their_own() {
        let mut icon = StationIcon::default();
        for _ in 0..StationIcon::MAX_SUB_ICONS {
            let position = find_free_spot(&icon);
            assert!(StationOutline::contains(position, SubIcon::DEFAULT_SIZE));
            assert!(icon.sub_icons.iter().all(|x| x.position != position));
            icon.sub_icons.push(SubIcon {
                position,
                ..create_icon().sub_icons[0]
            });
        }
    }
}
