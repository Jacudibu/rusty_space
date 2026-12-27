use crate::background::{BUBBLE_BORDER_COLOR, BUBBLE_COLOR};
use crate::icons::UiIcons;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::{Res, ResMut, Resource, Vec2};
use bevy_egui::egui::load::SizedTexture;
use bevy_egui::egui::{self, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use common::constants::{SECTOR_AREA_PERCENTAGE, SECTOR_SIZE};
use common::types::map_layout::MapLayout;
use common::types::map_settings::MapSettings;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::UniverseSeed;
use game_data::{AsteroidDataId, AsteroidManifest, ItemId, ItemManifest};
use hexx::Hex;
use map_generation::{MapResources, SectorKind, SectorSummary};
use std::collections::BTreeSet;

/// How far the corners of a sector are away from its center.
const HEX_SIZE: f32 = 24.0;

const START_BORDER_COLOR: Color32 = Color32::from_rgb(0, 200, 0);
const OPEN_GATE_COLOR: Color32 = Color32::from_rgb(0, 200, 0);
const CLOSED_GATE_COLOR: Color32 = Color32::from_rgb(90, 100, 150);

/// All images of asteroids are white, and too small to recognize their shape in here.
/// Starts all over again if there are more ores than that.
const ORE_COLORS: [Color32; 6] = [
    Color32::from_rgb(110, 200, 255),
    Color32::from_rgb(230, 140, 90),
    Color32::from_rgb(190, 130, 255),
    Color32::from_rgb(140, 230, 120),
    Color32::from_rgb(255, 215, 90),
    Color32::from_rgb(255, 130, 180),
];

const STAR_COLOR: Color32 = Color32::from_rgb(255, 225, 150);
const PLANET_COLOR: Color32 = Color32::from_rgb(200, 160, 120);

/// Every ore has a color of its own, based on the order of their ids.
pub fn color_of_ore(asteroids: &AsteroidManifest, ore: ItemId) -> Color32 {
    let ores: BTreeSet<_> = asteroids.iter().map(|(_, x)| x.material).collect();
    let index = ores.iter().position(|x| *x == ore).unwrap_or(0);
    ORE_COLORS[index % ORE_COLORS.len()]
}

/// Everything that fits onto the screen. Calculating it takes a few milliseconds, so that only happens if something changes.
#[derive(Resource, Default)]
pub struct MapPreview {
    calculated_for: Option<(u64, MapSettings, egui::Vec2)>,
    sectors: Vec<PreviewSector>,
    averages: Option<(u64, MapSettings, MapAverages)>,
}

/// It isn't that obvious what the settings lead to, so that's what players get to see next to them.
#[derive(Copy, Clone)]
pub struct MapAverages {
    pub gates_per_sector: f32,
    pub distance_between_clusters: f32,
}

struct PreviewSector {
    coordinate: Hex,
    summary: SectorSummary,
    is_start: bool,
    /// Which sectors they lead to, and whether they are already open when the game starts.
    gates: Vec<(Hex, bool)>,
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
            map_layout: &self.map_layout,
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::BLACK);
        for sector in &self.preview.sectors {
            view.draw_border(&painter, sector);
        }
        for sector in &self.preview.sectors {
            view.draw_gates(&painter, sector);
        }
        for sector in &self.preview.sectors {
            self.draw_content(
                &painter,
                view.position_of(sector.coordinate),
                sector,
                settings,
            );
        }

        let hovered = (response.hover_pos()).and_then(|x| view.sector_at(x, &self.preview.sectors));
        if let Some(sector) = hovered {
            response.on_hover_text_at_pointer(self.describe(sector));
        }
    }

    /// Works no matter whether the preview is visible.
    pub fn averages(&mut self, seed: u64, settings: &MapSettings) -> MapAverages {
        if let Some((known_seed, known_settings, averages)) = &self.preview.averages
            && *known_seed == seed
            && known_settings == settings
        {
            return *averages;
        }
        let map = (self.resources).generator(UniverseSeed::from_seed(seed), settings);
        let averages = MapAverages {
            gates_per_sector: map.average_gates_per_sector(),
            distance_between_clusters: map.average_distance_between_clusters(),
        };
        self.preview.averages = Some((seed, settings.clone(), averages));
        averages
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
        let start_sectors = start.sectors();
        let view = View {
            center: Pos2::ZERO,
            map_layout: &self.map_layout,
        };
        // Sectors at the border are only visible in parts, but there shouldn't be any holes. Not even the largest ones
        // should be missing
        let border = SectorSize::LARGEST.scale() * HEX_SIZE;
        let visible_area = Rect::from_center_size(Pos2::ZERO, size).expand(border);
        let radius = (visible_area.size().length() / 2.0 / HEX_SIZE) as u32;
        let sectors = Hex::ZERO
            .range(radius)
            .filter(|x| visible_area.contains(view.position_of(*x)))
            .filter(|x| map.has_sector(*x));

        let sectors = sectors
            .map(|coordinate| PreviewSector {
                coordinate,
                summary: map.summary_of(coordinate),
                is_start: start_sectors.contains(&coordinate),
                gates: map
                    .connected_sectors(coordinate)
                    .into_iter()
                    .map(|x| (x, start.is_connected(coordinate, x)))
                    .collect(),
            })
            .collect();
        self.preview.sectors = sectors;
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
                draw_icon(painter, self.icons.star, center, 18.0 * scale, STAR_COLOR);
                for i in 0..summary.gases.len() {
                    let direction = egui::Vec2::angled(0.5 + 1.1 * i as f32);
                    let position = center + 14.0 * scale * direction;
                    draw_icon(painter, self.icons.planet, position, 8.0, PLANET_COLOR);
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
                let color = color_of_ore(&self.asteroids, ore);
                let amount = amount.div_ceil(ASTEROIDS_PER_ICON) as usize;
                std::iter::repeat_n((self.icons.asteroids[id], size, color), amount)
            })
            .collect();
        for (i, (icon, size, color)) in icons.iter().enumerate() {
            let distance = radius * ((i as f32 + 0.5) / icons.len() as f32).sqrt();
            let direction = egui::Vec2::angled(i as f32 * GOLDEN_ANGLE);
            draw_icon(painter, *icon, center + distance * direction, *size, *color);
        }
    }

    fn describe(&self, sector: &PreviewSector) -> String {
        let SectorSummary {
            kind,
            size,
            asteroids,
            gases,
        } = &sector.summary;
        let mut result = match kind {
            SectorKind::Empty => "Empty sector".to_string(),
            SectorKind::AsteroidField => "Asteroid field".to_string(),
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

fn draw_icon(painter: &Painter, icon: SizedTexture, center: Pos2, size: f32, color: Color32) {
    let entire_image = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let rect = Rect::from_center_size(center, vec2(size, size));
    painter.image(icon.id, rect, entire_image, color);
}

/// Where everything is on the screen. Just like on the actual map, the start is in the center, and Y goes up.
struct View<'a> {
    center: Pos2,
    map_layout: &'a MapLayout,
}

impl View<'_> {
    const SCALE: f32 = HEX_SIZE / SECTOR_SIZE;

    fn to_screen(&self, position: Vec2) -> Pos2 {
        self.center + Self::SCALE * vec2(position.x, -position.y)
    }

    fn position_of(&self, sector: Hex) -> Pos2 {
        self.to_screen(self.map_layout.hex_layout.hex_to_world_pos(sector))
    }

    fn sector_at<'a>(
        &self,
        position: Pos2,
        sectors: &'a [PreviewSector],
    ) -> Option<&'a PreviewSector> {
        let position = (position - self.center) / Self::SCALE;
        let position = Vec2::new(position.x, -position.y);
        let find = |coordinate| sectors.iter().find(|x| x.coordinate == coordinate);
        let size_of = |coordinate| find(coordinate).map(|x| x.summary.size);
        let (coordinate, _) = self.map_layout.sector_at(position, size_of)?;
        find(coordinate)
    }

    fn draw_border(&self, painter: &Painter, sector: &PreviewSector) {
        let center = self
            .map_layout
            .hex_layout
            .hex_to_world_pos(sector.coordinate);
        // There has to be some space between two borders, even though everything is that small
        let shrink = 0.94 / SECTOR_AREA_PERCENTAGE;
        let corners = self
            .map_layout
            .edges_of(sector.summary.size)
            .map(|[corner, _]| self.to_screen(center + shrink * corner));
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
        let center = self.position_of(sector.coordinate);
        for (leads_to, is_open) in &sector.gates {
            let (width, color) = if *is_open {
                (2.0, OPEN_GATE_COLOR)
            } else {
                (1.5, CLOSED_GATE_COLOR)
            };
            painter.line_segment(
                [center, self.position_of(*leads_to)],
                Stroke::new(width, color),
            );
        }
    }
}
