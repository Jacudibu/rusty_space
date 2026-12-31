use crate::ship_templates::draft::Draft;
use crate::ship_templates::{DesignContext, ModuleChoice};
use bevy::math::ops;
use bevy_egui::egui::{
    self, Align2, Color32, FontId, Image, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2,
};
use game_data::{GunKind, ShipModuleEffect, ShipModuleId, ShipSlot, ShipSlotKind, ShipSlotMount};

const BACKGROUND: Color32 = Color32::from_gray(40);
const SLOT_COLOR: Color32 = Color32::from_gray(8);
/// The part of the picture that's covered by the hull. Firing ranges need the rest of it.
const HULL_SIZE: f32 = 0.62;
/// Otherwise, nobody would be able to see its slots.
const HULL_BRIGHTNESS: f32 = 0.3;
const LEGEND_HEIGHT: f32 = 20.0;
const ARC_OPACITY: f32 = 0.2;

pub const GUN_KINDS: [GunKind; 3] = [GunKind::Beam, GunKind::Kinetic, GunKind::Explosive];

const fn color_of_gun(kind: GunKind) -> Color32 {
    match kind {
        GunKind::Beam => Color32::from_rgb(0x5c, 0xc8, 0xff),
        GunKind::Kinetic => Color32::from_rgb(0xff, 0xd2, 0x4a),
        GunKind::Explosive => Color32::from_rgb(0xff, 0x7a, 0x4a),
    }
}

pub const fn color_of(effect: &ShipModuleEffect) -> Color32 {
    match effect {
        ShipModuleEffect::Gun { kind, .. } => color_of_gun(*kind),
        _ => Color32::WHITE,
    }
}

/// A large picture of the ship. Players click on the slots to select them, and a right click empties them.
pub fn draw(
    ui: &mut Ui,
    context: &DesignContext,
    draft: &mut Draft,
    selected: &mut usize,
    hovered: Option<ModuleChoice>,
) {
    let height = ui.available_height() / 2.0;
    let size = egui::vec2(ui.available_width(), height);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let picture = Picture {
        rect,
        scale: height * HULL_SIZE / context.icons.hull_sizes[&draft.hull].max_elem(),
        hull_size: context.icons.hull_sizes[&draft.hull],
        painter: ui.painter_at(rect),
    };
    picture.painter.rect_filled(rect, 4.0, BACKGROUND);

    let slots = draft.slots(context);
    let modules = match hovered {
        Some(choice) => draft.modules_with(context, *selected, choice),
        None => draft.modules(context),
    };
    picture.draw_ranges(context, slots, &modules);
    let hull = context.hull_icon(draft.hull);
    let [red, green, blue, _] = hull.color.to_array();
    let darken = |x: u8| (f32::from(x) * HULL_BRIGHTNESS) as u8;
    let color = Color32::from_rgb(darken(red), darken(green), darken(blue));
    let hull = Image::from(hull).tint(color);
    let hull_size = picture.hull_size * picture.scale;
    hull.paint_at(ui, Rect::from_center_size(rect.center(), hull_size));

    let mut emptied = None;
    for (index, (slot, module)) in slots.iter().zip(&modules).enumerate() {
        let square = picture.square_of(slot);
        let response = ui.interact(square, ui.id().with(("slot", index)), Sense::click());
        let name = module.map_or("Empty", |x| &context.game_data.ship_modules[x].name);
        if response.clicked() || response.secondary_clicked() {
            *selected = index;
        }
        if response.secondary_clicked() {
            emptied = Some(index);
        }
        let is_highlighted = *selected == index || response.hovered();
        picture.draw_slot(
            ui,
            context,
            slot,
            *module,
            is_highlighted,
            *selected == index,
        );
        let kind = ShipSlotKind::from(slot.kind);
        response.on_hover_text(format!("{kind:?} Slot ({:?}): {name}", slot.size));
    }
    if let Some(index) = emptied {
        let choice = ModuleChoice {
            module: None,
            is_for_all: false,
        };
        draft.choose(context, index, choice);
    }
    draw_legend(ui, context, &modules);
}

/// It's always there, otherwise everything below it would move.
fn draw_legend(ui: &mut Ui, context: &DesignContext, modules: &[Option<ShipModuleId>]) {
    let modules = modules.iter().flatten();
    let kinds: Vec<_> = modules
        .flat_map(|id| context.game_data.ship_modules[*id].sizes.values())
        .filter_map(|x| match x.effect {
            ShipModuleEffect::Gun { kind, .. } => Some(kind),
            _ => None,
        })
        .collect();
    ui.allocate_ui(egui::vec2(ui.available_width(), LEGEND_HEIGHT), |ui| {
        ui.set_min_height(LEGEND_HEIGHT);
        ui.horizontal(|ui| {
            if kinds.is_empty() {
                ui.weak("This ship is unarmed");
                return;
            }
            for kind in GUN_KINDS.into_iter().filter(|x| kinds.contains(x)) {
                ui.colored_label(color_of_gun(kind), format!("{kind:?}"));
            }
            ui.weak("Filled: weapons, dashed: turrets").on_hover_text(
                "Ranges can be compared with each other, but not with the size of the ship",
            );
        });
    });
}

/// The area in which the ship is drawn.
struct Picture {
    rect: Rect,
    /// Pixels for each unit of the hull.
    scale: f32,
    hull_size: Vec2,
    painter: Painter,
}

impl Picture {
    /// The positions of slots start in the upper left corner of the hull, just like those on the screen.
    fn position_of(&self, slot: &ShipSlot) -> Pos2 {
        let position = egui::vec2(slot.position.x, slot.position.y);
        self.rect.center() + (position - self.hull_size / 2.0) * self.scale
    }

    fn square_of(&self, slot: &ShipSlot) -> Rect {
        let size = Vec2::splat(2.0 * slot.radius() * self.scale);
        Rect::from_center_size(self.position_of(slot), size)
    }

    /// They start at the edge of the hull, and the longest one of all modules is at the edge of the picture.
    fn draw_ranges(
        &self,
        context: &DesignContext,
        slots: &[ShipSlot],
        modules: &[Option<ShipModuleId>],
    ) {
        let all_modules = context.game_data.ship_modules.iter();
        let ranges = all_modules.flat_map(|(_, x)| x.sizes.values());
        let ranges = ranges.filter_map(|x| match x.effect {
            ShipModuleEffect::Gun { range, .. } => Some(range),
            _ => None,
        });
        let longest_range = ranges.max().unwrap_or(1) as f32;
        let shortest = self.hull_size.max_elem() * self.scale / 2.0;
        let longest = self.rect.height() / 2.0 - 4.0;

        let mut circles = Vec::new();
        for (slot, module) in slots.iter().zip(modules) {
            let Some(module) = module.and_then(|x| {
                let module = context.game_data.ship_modules.get(&x)?;
                module.version_for(slot)
            }) else {
                continue;
            };
            let ShipModuleEffect::Gun { kind, range, .. } = module.effect else {
                continue;
            };
            let color = color_of_gun(kind);
            let radius = shortest + (longest - shortest) * range as f32 / longest_range;
            match slot.kind {
                ShipSlotMount::Weapon { arc, direction } => {
                    self.draw_arc(slot, arc, direction, radius, color);
                }
                // All of them start at the center of the ship, so there's no need to draw the same one again
                ShipSlotMount::Turret if !circles.contains(&(kind, range)) => {
                    circles.push((kind, range));
                    let points = points_on_arc(self.rect.center(), radius, 0.0, 360.0);
                    let stroke = Stroke::new(1.0, color);
                    self.painter
                        .extend(Shape::dashed_line(&points, stroke, 5.0, 5.0));
                }
                _ => {}
            }
        }
    }

    /// Starts at the gun, but ranges are measured from the center of the ship. So it ends at the same distance as the circle
    /// of a turret with the same range.
    fn draw_arc(&self, slot: &ShipSlot, arc: f32, direction: f32, radius: f32, color: Color32) {
        let start = self.position_of(slot);
        let points = points_in_range(start - self.rect.center(), radius, direction, arc);

        let mut mesh = Mesh::default();
        let fill = color.gamma_multiply(ARC_OPACITY);
        mesh.colored_vertex(start, fill);
        let points: Vec<_> = points.into_iter().map(|x| start + x).collect();
        for (index, point) in points.iter().enumerate() {
            mesh.colored_vertex(*point, fill);
            if index > 0 {
                mesh.add_triangle(0, index as u32, index as u32 + 1);
            }
        }
        self.painter.add(Shape::mesh(mesh));
        let outline = [start].into_iter().chain(points).collect();
        self.painter
            .add(Shape::closed_line(outline, Stroke::new(1.0, color)));
    }

    /// Every kind of slot has its own shape.
    fn draw_slot(
        &self,
        ui: &Ui,
        context: &DesignContext,
        slot: &ShipSlot,
        module: Option<ShipModuleId>,
        is_highlighted: bool,
        is_selected: bool,
    ) {
        let square = self.square_of(slot);
        let fill = if is_selected {
            ui.visuals().selection.bg_fill
        } else {
            SLOT_COLOR
        };
        let stroke = if is_highlighted {
            Stroke::new(2.0, Color32::WHITE)
        } else {
            Stroke::new(1.0, Color32::GRAY)
        };
        let radius = square.width() / 2.0;
        let center = square.center();
        self.painter.add(match slot.kind {
            ShipSlotMount::Turret => egui::epaint::CircleShape {
                center,
                radius,
                fill,
                stroke,
            }
            .into(),
            ShipSlotMount::Internal => Shape::rect_filled(square, 2.0, fill),
            ShipSlotMount::Weapon { .. } => {
                let shoulder = center.y - radius * 0.3;
                Shape::convex_polygon(
                    vec![
                        square.left_bottom(),
                        egui::pos2(square.left(), shoulder),
                        square.center_top(),
                        egui::pos2(square.right(), shoulder),
                        square.right_bottom(),
                    ],
                    fill,
                    stroke,
                )
            }
        });
        if slot.kind == ShipSlotMount::Internal {
            self.painter
                .rect_stroke(square, 2.0, stroke, egui::StrokeKind::Middle);
        }

        let version = module.and_then(|x| {
            let module = context.game_data.ship_modules.get(&x)?;
            Some((x, module.version_for(slot)?))
        });
        if let Some((id, version)) = version {
            let image = Image::from(context.icons.ship_modules[&id]);
            let image = image.tint(color_of(&version.effect));
            image.paint_at(ui, square.scale_from_center(0.65));
        } else {
            self.painter.text(
                center,
                Align2::CENTER_CENTER,
                format!("{:?}", slot.size),
                FontId::proportional(11.0),
                Color32::LIGHT_GRAY,
            );
        }
    }
}

/// Zero points upwards, and everything else is clockwise in degrees.
fn direction_of(degrees: f32) -> Vec2 {
    let (sin, cos) = ops::sin_cos(degrees.to_radians());
    egui::vec2(sin, -cos)
}

/// Every direction in between, all of them in degrees.
fn directions_within(start: f32, arc: f32) -> impl Iterator<Item = Vec2> {
    const DEGREES_PER_STEP: f32 = 4.0;
    let steps = (arc / DEGREES_PER_STEP).ceil().max(1.0) as u32;
    (0..=steps).map(move |x| direction_of(start + arc * x as f32 / steps as f32))
}

fn points_on_arc(center: Pos2, radius: f32, start: f32, arc: f32) -> Vec<Pos2> {
    let directions = directions_within(start, arc);
    directions.map(|x| center + x * radius).collect()
}

/// The furthest points a gun is able to hit, relative to the gun.
///
/// # Arguments
/// - `gun`: Its position, relative to the center of the ship.
/// - `radius`: The distance between the center of the ship and all of these points.
fn points_in_range(gun: Vec2, radius: f32, direction: f32, arc: f32) -> Vec<Vec2> {
    let directions = directions_within(direction - arc / 2.0, arc);
    directions
        .map(|x| {
            let forward = gun.dot(x);
            let distance = forward * forward - gun.length_sq() + radius * radius;
            x * (distance.max(0.0).sqrt() - forward).max(0.0)
        })
        .collect()
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::center(Vec2::ZERO, 0.0)]
    #[case::front(egui::vec2(-30.0, -60.0), 0.0)]
    #[case::facing_right(egui::vec2(30.0, 20.0), 90.0)]
    fn ranges_are_measured_from_the_center(#[case] gun: Vec2, #[case] direction: f32) {
        let points = points_in_range(gun, 100.0, direction, 40.0);
        for point in &points {
            assert!(((gun + *point).length() - 100.0).abs() < 0.01, "{point:?}");
            // Nothing outside of the arc
            let cos = point.normalized().dot(direction_of(direction));
            assert!(cos >= ops::cos(20.1_f32.to_radians()), "{point:?}");
        }
        assert!(points.len() > 5);
    }
}
