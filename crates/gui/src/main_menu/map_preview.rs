use crate::background::{BUBBLE_BORDER_COLOR, BUBBLE_COLOR};
use crate::icons::{Icon, UiIcons};
use bevy::color::Color;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::{Res, ResMut, Resource, Vec2};
use bevy_egui::egui::{self, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use common::constants::{SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
use common::types::map_layout::MapLayout;
use common::types::map_settings::MapSettings;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::UniverseSeed;
use game_data::{AsteroidDataId, AsteroidManifest, ItemManifest};
use graphics::color_of_star;
use map_generation::{MapResources, SectorKind, SectorSummary};
use std::f32::consts::TAU;

/// How far the corners of a sector are away from its center.
const HEX_SIZE: f32 = 24.0;

const START_BORDER_COLOR: Color32 = Color32::from_rgb(0, 200, 0);
const OPEN_GATE_COLOR: Color32 = Color32::from_rgb(0, 200, 0);
const CLOSED_GATE_COLOR: Color32 = Color32::from_rgb(90, 100, 150);

const PLANET_COLOR: Color = Color::srgb_u8(200, 160, 120);

/// Everything that fits onto the screen. Calculating it takes a few milliseconds, so that only happens if something changes.
#[derive(Resource, Default)]
pub struct MapPreview {
    calculated_for: Option<(u64, MapSettings, egui::Vec2)>,
    sectors: Vec<PreviewSector>,
    average_gates: Option<(u64, MapSettings, f32)>,
}

struct PreviewSector {
    /// Its center in global space.
    position: Vec2,
    summary: SectorSummary,
    is_start: bool,
    /// The centers of all sectors they lead to, and whether they are open without anyone having to do something for it.
    gates: Vec<(Vec2, bool)>,
}

/// The map as it would be if somebody opened every single gate. It doesn't matter in which order that happens.
#[derive(SystemParam)]
pub struct MapPreviewParams<'w> {
    preview: ResMut<'w, MapPreview>,
    resources: MapResources<'w>,
    map_layout: Res<'w, MapLayout>,
    asteroids: Res<'w, AsteroidManifest>,
    items: Res<'w, ItemManifest>,
    icons: Res<'w, UiIcons>,
}

impl MapPreviewParams<'_> {
    /// Shows as many sectors as possible. There's no way to look at any others.
    pub fn draw(&mut self, ui: &mut Ui, size: egui::Vec2, seed: u64, settings: &MapSettings) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        self.update(size, seed, settings);
        let view = View {
            center: rect.center(),
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::BLACK);
        for sector in &self.preview.sectors {
            view.draw_border(&painter, sector, &self.map_layout);
        }
        for sector in &self.preview.sectors {
            view.draw_gates(&painter, sector);
        }
        for sector in &self.preview.sectors {
            let center = view.to_screen(sector.position);
            self.draw_content(&painter, center, sector, settings);
        }

        let hovered = response.hover_pos().and_then(|x| {
            let position = view.to_global(x);
            let mut sectors = self.preview.sectors.iter();
            sectors.find(|x| {
                let local_position = position - x.position;
                (self.map_layout).is_within_sector(x.summary.size, local_position)
            })
        });
        if let Some(sector) = hovered {
            response.on_hover_text_at_pointer(self.describe(sector));
        }
    }

    /// How many of them every sector has. Works no matter whether the preview is visible.
    pub fn average_gates(&mut self, seed: u64, settings: &MapSettings) -> f32 {
        if let Some((known_seed, known_settings, average)) = &self.preview.average_gates
            && *known_seed == seed
            && known_settings == settings
        {
            return *average;
        }
        let map = (self.resources).generator(UniverseSeed::from_seed(seed), settings);
        let average = map.average_gates_per_sector();
        self.preview.average_gates = Some((seed, settings.clone(), average));
        average
    }

    fn update(&mut self, size: egui::Vec2, seed: u64, settings: &MapSettings) {
        let is_up_to_date = self.preview.calculated_for.as_ref().is_some_and(
            |(known_seed, known_settings, known_size)| {
                *known_seed == seed && known_settings == settings && *known_size == size
            },
        );
        if is_up_to_date {
            return;
        }

        let map = (self.resources).generator(UniverseSeed::from_seed(seed), settings);
        let start = map.starting_area();
        let view = View { center: Pos2::ZERO };
        // Sectors at the border are only visible in parts, but there shouldn't be any holes. Not even the largest ones
        // should be missing
        let border = SectorSize::LARGEST.scale() * HEX_SIZE;
        let visible_area = Rect::from_center_size(Pos2::ZERO, size).expand(border);
        let radius = visible_area.size().length() / 2.0 / View::SCALE;
        let position_of = |x| (self.map_layout).to_global_position(map.position_of(x));

        let sectors = map.sectors_within(radius).filter_map(|coordinate| {
            let position = position_of(coordinate);
            let is_start = start.sectors().contains(&coordinate);
            let cluster = map.cluster_of(coordinate);
            let gates = map.connected_sectors(coordinate).into_iter();
            let gates = gates.map(|x| {
                let is_open = cluster.contains(&x) || (is_start && start.sectors().contains(&x));
                (position_of(x), is_open)
            });
            let is_visible = visible_area.contains(view.to_screen(position));
            is_visible.then(|| PreviewSector {
                position,
                summary: map.summary_of(coordinate),
                is_start,
                gates: gates.collect(),
            })
        });
        self.preview.sectors = sectors.collect();
        self.preview.calculated_for = Some((seed, settings.clone(), size));
    }

    fn draw_content(
        &self,
        painter: &Painter,
        center: Pos2,
        sector: &PreviewSector,
        settings: &MapSettings,
    ) {
        let summary = &sector.summary;
        let scale = summary.size.scale();
        match summary.kind {
            SectorKind::Empty => {}
            SectorKind::AsteroidField => {
                // Fits into a hexagon together with the size of the icons
                let radius = HEX_SIZE * 0.68 * scale;
                self.draw_asteroids(painter, center, radius, &summary.asteroids, settings);
            }
            SectorKind::StarSystem => {
                if let Some(class) = summary.star {
                    let star = self.icons.star.with_color(color_of_star(class));
                    draw_icon(painter, star, center, 18.0 * scale);
                }
                let planet = self.icons.planet.with_color(PLANET_COLOR);
                // Always in the same place, no matter which orbit it's on
                self.draw_asteroid_belt(painter, center, 17.0 * scale, &summary.asteroids);
                for i in 0..summary.gases.len() {
                    let direction = egui::Vec2::angled(0.5 + 1.1 * i as f32);
                    let position = center + 14.0 * scale * direction;
                    draw_icon(painter, planet, position, 8.0);
                }
            }
        }
    }

    /// The denser a field is, the more of them there are. The richer it is, the bigger they are.
    fn draw_asteroids(
        &self,
        painter: &Painter,
        center: Pos2,
        radius: f32,
        asteroids: &[(AsteroidDataId, u32)],
        settings: &MapSettings,
    ) {
        const ASTEROIDS_PER_ICON: u32 = 40;
        /// Spreads any amount of points evenly, which is also how sunflowers arrange their seeds.
        const GOLDEN_ANGLE: f32 = 2.399_963;

        let icons: Vec<_> = asteroids
            .iter()
            .flat_map(|(id, amount)| {
                let ore = self.asteroids[*id].material;
                let richness = settings.ore(ore).richness.0 as f32 / 100.0;
                let size = 7.0 * ops::powf(richness, 0.35);
                let amount = amount.div_ceil(ASTEROIDS_PER_ICON) as usize;
                std::iter::repeat_n((self.icons.asteroids[id], size), amount)
            })
            .collect();
        for (i, (icon, size)) in icons.iter().enumerate() {
            let distance = radius * ((i as f32 + 0.5) / icons.len() as f32).sqrt();
            let direction = egui::Vec2::angled(i as f32 * GOLDEN_ANGLE);
            draw_icon(painter, *icon, center + distance * direction, *size);
        }
    }

    /// That's just a hint, none of the settings have an effect on it.
    fn draw_asteroid_belt(
        &self,
        painter: &Painter,
        center: Pos2,
        radius: f32,
        asteroids: &[(AsteroidDataId, u32)],
    ) {
        const ICONS: usize = 16;
        /// If there's a second kind of asteroids, every fourth one belongs to it.
        const ICONS_PER_KIND: usize = 4;

        let Some((main, _)) = asteroids.last() else {
            return;
        };
        for i in 0..ICONS {
            let is_other = i % ICONS_PER_KIND == 0;
            let kind = if is_other { &asteroids[0].0 } else { main };
            let direction = egui::Vec2::angled(TAU * i as f32 / ICONS as f32);
            draw_icon(
                painter,
                self.icons.asteroids[kind],
                center + radius * direction,
                4.0,
            );
        }
    }

    fn describe(&self, sector: &PreviewSector) -> String {
        let SectorSummary {
            kind,
            size,
            asteroids,
            gases,
            ..
        } = &sector.summary;
        let mut result = match kind {
            SectorKind::Empty => "Empty sector".to_string(),
            SectorKind::AsteroidField => "Asteroid field".to_string(),
            SectorKind::StarSystem if !asteroids.is_empty() => {
                "Star system with an asteroid belt".to_string()
            }
            SectorKind::StarSystem => "Star system".to_string(),
        };
        if *size != SectorSize::NORMAL {
            result += &format!("\nSize: {} %", size.percentage());
        }
        for (id, amount) in asteroids {
            let ore = &self.items[self.asteroids[*id].material].name;
            result += &format!("\n{amount} asteroids with {ore}");
        }
        for gas in gases {
            result += &format!("\nGas giant with {}", self.items[*gas].name);
        }
        let gates = sector.gates.len();
        let plural = if gates == 1 { "" } else { "s" };
        result += &format!("\n{gates} gate{plural}");
        result
    }
}

fn draw_icon(painter: &Painter, icon: Icon, center: Pos2, size: f32) {
    let entire_image = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let rect = Rect::from_center_size(center, vec2(size, size));
    painter.image(icon.texture.id, rect, entire_image, icon.color);
}

/// Where everything is on the screen. Just like on the actual map, the start is in the center, and Y goes up.
struct View {
    center: Pos2,
}

impl View {
    const SCALE: f32 = HEX_SIZE / SECTOR_SIZE;

    fn to_screen(&self, position: Vec2) -> Pos2 {
        self.center + Self::SCALE * vec2(position.x, -position.y)
    }

    fn to_global(&self, position: Pos2) -> Vec2 {
        let position = (position - self.center) / Self::SCALE;
        Vec2::new(position.x, -position.y)
    }

    fn draw_border(&self, painter: &Painter, sector: &PreviewSector, map_layout: &MapLayout) {
        // There has to be some space between two borders, even though everything is that small
        let shrink = 0.94 / SECTOR_AREA_PERCENTAGE;
        let corners = map_layout
            .edges_of(sector.summary.size)
            .map(|[corner, _]| self.to_screen(sector.position + shrink * corner));
        let border_color = if sector.is_start {
            START_BORDER_COLOR
        } else {
            BUBBLE_BORDER_COLOR
        };
        painter.add(Shape::convex_polygon(
            corners.into(),
            BUBBLE_COLOR,
            Stroke::new(1.0, border_color),
        ));
    }

    /// Both sides draw the same line, because the other one might be too far away to be a part of the preview.
    fn draw_gates(&self, painter: &Painter, sector: &PreviewSector) {
        let center = self.to_screen(sector.position);
        for (leads_to, is_open) in &sector.gates {
            let (width, color) = if *is_open {
                (2.0, OPEN_GATE_COLOR)
            } else {
                (1.5, CLOSED_GATE_COLOR)
            };
            painter.line_segment(
                [center, self.to_screen(*leads_to)],
                Stroke::new(width, color),
            );
        }
    }
}
