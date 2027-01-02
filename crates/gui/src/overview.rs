//! What's going on in every sector, as soon as the camera is too far away to see it. [MapOverview] decides when that is,
//! and `graphics` draws everything below the text.

use crate::icons::{Icon, UiIcons};
use bevy::app::{App, Plugin, Update};
use bevy::color::Color;
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    Added, DetectChanges, Entity, Has, IntoScheduleConfigs, Name, OnExit, Query, Res, ResMut,
    Resource, Single, Transform, With, in_state,
};
use bevy_egui::egui::{
    Align2, Color32, CornerRadius, FontId, Galley, LayerId, Painter, Pos2, Rect, Stroke, Vec2,
    pos2, vec2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::components::celestials::{Celestial, GasGiant, Star};
use common::components::ship_behavior::ShipBehavior;
use common::components::{
    AsteroidBelt, Faction, HasColony, LocalPlayerFaction, OnPlanet, Owner, Sector, SectorContents,
    SectorWithAsteroids, Ship, Station, StationExtensions,
};
use common::constants::{BevyResult, NEUTRAL_COLOR, SECTOR_INCIRCLE_RADIUS};
use common::energy_demand::EnergyDemand;
use common::session_data::{FleetId, Fleets};
use common::simulation_time::SimulationTime;
use common::states::ApplicationState;
use common::types::entity_id_map::{FactionIdMap, GeneratorIdMap};
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::spectral_class::SpectralClass;
use economy::Inventory;
use game_data::{AsteroidManifest, ENERGY_CELL_ITEM_ID, ItemId};
use graphics::color_of_star;
use map_generation::CurrentMap;
use player_input::{MainCamera, MapOverview};
use std::collections::BTreeMap;
use std::sync::Arc;

const TEXT_COLOR: Color32 = Color32::from_gray(235);
const OUTLINE_COLOR: Color32 = Color32::from_black_alpha(170);
const LOW_ENERGY_COLOR: Color32 = Color32::from_rgb(255, 90, 70);
const PLANET_COLOR: Color = Color::srgb_u8(200, 160, 120);
const GAS_GIANT_COLOR: Color = Color::srgb_u8(140, 175, 225);

/// Less than that share of its storage, and somebody should take care of the generator.
const LOW_ENERGY: f32 = 0.25;

/// How wide a normal sector is on the screen if everything inside has its original size.
const ORIGINAL_WIDTH: f32 = 165.0;

pub struct OverviewPlugin;
impl Plugin for OverviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClustersOnMap>();
        app.init_resource::<FleetsOnMap>();
        app.add_systems(
            Update,
            (find_clusters, find_fleets).run_if(in_state(ApplicationState::InGame)),
        );
        app.add_systems(
            EguiPrimaryContextPass,
            draw_overview.run_if(in_state(ApplicationState::InGame)),
        );
        app.add_systems(
            OnExit(ApplicationState::InGame),
            |mut clusters: ResMut<ClustersOnMap>, mut fleets: ResMut<FleetsOnMap>| {
                clusters.names.clear();
                fleets.by_sector.clear();
            },
        );
    }
}

/// The name of the cluster every sector belongs to.
#[derive(Resource, Default)]
pub struct ClustersOnMap {
    pub names: HashMap<Entity, String>,
}

/// Sectors never change their cluster, so this only needs to happen when somebody opens a gate.
fn find_clusters(
    new_sectors: Query<(Entity, &Name, &Sector), Added<Sector>>,
    map: CurrentMap,
    mut clusters: ResMut<ClustersOnMap>,
) {
    if new_sectors.is_empty() {
        return;
    }
    let generator = map.generator();
    for (entity, name, sector) in &new_sectors {
        // The test universes have their own maps without any clusters
        let is_generated = generator.name_of(sector.coordinate) == name.as_str();
        let cluster = is_generated.then(|| generator.name_of_cluster_with(sector.coordinate));
        let cluster = cluster.flatten().unwrap_or_else(|| name.to_string());
        clusters.names.insert(entity, cluster);
    }
}

/// Fleets are wherever most of their ships are.
#[derive(Resource, Default)]
struct FleetsOnMap {
    by_sector: HashMap<Entity, Vec<FleetId>>,
}

fn find_fleets(
    overview: Res<MapOverview>,
    simulation_time: Res<SimulationTime>,
    ships: Query<(&ShipBehavior<FleetBehavior>, &SectorPosition), With<Ship>>,
    mut fleets: ResMut<FleetsOnMap>,
) {
    if !overview.is_visible() || !(simulation_time.is_changed() || overview.is_changed()) {
        return;
    }
    let mut ships_per_sector = BTreeMap::<FleetId, BTreeMap<Entity, u32>>::new();
    for (behavior, position) in &ships {
        let sectors = ships_per_sector.entry(behavior.fleet).or_default();
        *sectors.entry(position.sector.into()).or_default() += 1;
    }
    fleets.by_sector.clear();
    for (fleet, sectors) in ships_per_sector {
        if let Some((sector, _)) = sectors.into_iter().max_by_key(|(_, amount)| *amount) {
            fleets.by_sector.entry(sector).or_default().push(fleet);
        }
    }
}

/// Everything we need to know about the universe.
#[derive(SystemParam)]
struct OverviewParams<'w, 's> {
    overview: Res<'w, MapOverview>,
    icons: Res<'w, UiIcons>,
    asteroids: Res<'w, AsteroidManifest>,
    clusters: Res<'w, ClustersOnMap>,
    fleets_on_map: Res<'w, FleetsOnMap>,
    fleets: Res<'w, Fleets>,
    player: Res<'w, LocalPlayerFaction>,
    faction_ids: Res<'w, FactionIdMap>,
    factions: Query<'w, 's, &'static Faction>,
    generator_ids: Res<'w, GeneratorIdMap>,
    generators: Query<'w, 's, (&'static common::components::Generator, &'static Inventory)>,
    energy_demand: EnergyDemand<'w, 's>,
    #[allow(clippy::type_complexity)]
    sectors: Query<
        'w,
        's,
        (
            Entity,
            &'static Name,
            &'static Sector,
            Option<&'static Owner>,
            Option<&'static SectorContents<Station>>,
            Option<&'static SectorContents<Celestial>>,
            Option<&'static SectorWithAsteroids>,
            Option<&'static AsteroidBelt>,
        ),
    >,
    stations: Query<'w, 's, (&'static Owner, Has<OnPlanet>, &'static StationExtensions)>,
    #[allow(clippy::type_complexity)]
    celestials: Query<
        'w,
        's,
        (
            &'static Celestial,
            Has<Star>,
            Has<GasGiant>,
            Option<&'static HasColony>,
        ),
    >,
}

impl OverviewParams<'_, '_> {
    fn color_of(&self, faction: &PersistentFactionId) -> Color {
        let faction = self.faction_ids.get_entity(faction);
        let faction = faction.and_then(|x| self.factions.get(x.into()).ok());
        faction.map_or(NEUTRAL_COLOR, |x| x.faction_color)
    }

    /// The share of the storage that's filled with energy cells. None if nobody owns the sector.
    fn energy_in(&self, entity: Entity, sector: &Sector, owner: Option<&Owner>) -> Option<f32> {
        owner?;
        let generator = self.generator_ids.get_entity(&sector.coordinate)?;
        let (generator, inventory) = self.generators.get((*generator).into()).ok()?;
        let cells = inventory.get(&ENERGY_CELL_ITEM_ID).map_or(0, |x| x.current);
        let storage = self
            .energy_demand
            .storage_for(entity.into(), &generator.upgrades);
        Some((cells as f32 / storage.max(1) as f32).min(1.0))
    }

    /// The star and its planets, and everything that could be mined.
    fn celestials_and_ores(
        &self,
        celestials: Option<&SectorContents<Celestial>>,
        ores: &[ItemId],
    ) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut planets = Vec::new();
        for celestial in celestials.into_iter().flat_map(|x| x.iter()) {
            let Ok((celestial, is_star, is_gas_giant, colony)) =
                self.celestials.get(celestial.into())
            else {
                continue;
            };
            if is_star {
                let color = color_of_star(SpectralClass::new(celestial.mass));
                parts.push(Part::icon(self.icons.star.with_color(color), 30.0));
                continue;
            }
            let color = if is_gas_giant {
                GAS_GIANT_COLOR
            } else {
                PLANET_COLOR
            };
            let colony = colony.and_then(|x| self.stations.get(x.colony().into()).ok());
            let ring = colony.filter(|(_, _, extensions)| extensions.has_spaceport());
            planets.push((
                celestial.id,
                Part::Icon {
                    icon: self.icons.planet.with_color(color),
                    size: 14.0,
                    ring: ring.map(|(owner, ..)| to_color32(self.color_of(&owner.faction_id))),
                },
            ));
        }
        // They'd switch places all the time otherwise
        planets.sort_by_key(|(id, _)| *id);
        parts.extend(planets.into_iter().map(|(_, planet)| planet));

        let size = if parts.is_empty() { 24.0 } else { 16.0 };
        let mut asteroids: Vec<_> = (self.asteroids.iter())
            .filter(|(_, asteroid)| ores.contains(&asteroid.material))
            .map(|(id, asteroid)| (asteroid.material, self.icons.asteroids[id]))
            .collect();
        asteroids.sort_by_key(|(material, _)| *material);
        asteroids.dedup_by_key(|(material, _)| *material);
        parts.extend(
            asteroids
                .into_iter()
                .map(|(_, icon)| Part::icon(icon, size)),
        );
        parts
    }
}

/// Something in a row.
enum Part {
    Icon {
        icon: Icon,
        size: f32,
        /// There's a colony on that planet.
        ring: Option<Color32>,
    },
    Text(String, Color32),
    /// A text inside of a small box.
    Badge(String, Color32),
}

impl Part {
    fn icon(icon: Icon, size: f32) -> Self {
        let ring = None;
        Self::Icon { icon, size, ring }
    }
}

/// Draws text and icons with a size that depends on the camera.
struct Brush {
    painter: Painter,
    scale: f32,
}

impl Brush {
    const FONT_SIZE: f32 = 14.0;
    const GAP: f32 = 4.0;
    const PADDING: Vec2 = vec2(6.0, 2.0);

    fn layout(&self, text: String, size: f32, color: Color32) -> Arc<Galley> {
        let font = FontId::proportional(size * self.scale);
        self.painter.layout_no_wrap(text, font, color)
    }

    /// There might be ships right behind it, so it always needs an outline.
    fn draw_text(&self, center: Pos2, galley: Arc<Galley>) {
        let position = Align2::CENTER_CENTER.anchor_size(center, galley.size()).min;
        for offset in [
            vec2(-1.0, 0.0),
            vec2(1.0, 0.0),
            vec2(0.0, -1.0),
            vec2(0.0, 1.0),
        ] {
            self.painter.galley_with_override_text_color(
                position + offset,
                galley.clone(),
                OUTLINE_COLOR,
            );
        }
        self.painter.galley(position, galley, TEXT_COLOR);
    }

    /// Next to each other, with the center of the entire row at the given position.
    fn draw_row(&self, center: Pos2, parts: Vec<Part>) {
        let parts = parts.into_iter().map(|part| {
            let galley = match &part {
                Part::Icon { .. } => None,
                Part::Text(text, color) | Part::Badge(text, color) => {
                    let color = match part {
                        Part::Badge(..) => TEXT_COLOR,
                        _ => *color,
                    };
                    Some(self.layout(text.clone(), Self::FONT_SIZE, color))
                }
            };
            let width = match (&part, &galley) {
                (Part::Icon { size, .. }, _) => size * self.scale,
                (Part::Badge(..), Some(x)) => x.size().x + 2.0 * Self::PADDING.x * self.scale,
                (_, Some(x)) => x.size().x,
                _ => 0.0,
            };
            (part, galley, width)
        });
        let parts: Vec<_> = parts.collect();
        let gap = Self::GAP * self.scale;
        let gaps = gap * parts.len().saturating_sub(1) as f32;
        let total = gaps + parts.iter().map(|(.., width)| width).sum::<f32>();

        let mut x = center.x - total / 2.0;
        for (part, galley, width) in parts {
            let center = pos2(x + width / 2.0, center.y);
            match (part, galley) {
                (Part::Icon { icon, size, ring }, _) => {
                    icon.draw(&self.painter, center, size * self.scale);
                    if let Some(color) = ring {
                        let radius = (size / 2.0 + 1.5) * self.scale;
                        (self.painter).circle_stroke(center, radius, Stroke::new(1.5, color));
                    }
                }
                (Part::Badge(_, color), Some(galley)) => {
                    let size = galley.size() + 2.0 * Self::PADDING * self.scale;
                    self.painter.rect(
                        Rect::from_center_size(center, size),
                        CornerRadius::same((size.y / 2.0) as u8),
                        color.gamma_multiply(0.45),
                        Stroke::new(1.0, color),
                        bevy_egui::egui::StrokeKind::Inside,
                    );
                    self.draw_text(center, galley);
                }
                (_, Some(galley)) => self.draw_text(center, galley),
                _ => {}
            }
            x += width + gap;
        }
    }
}

fn to_color32(color: Color) -> Color32 {
    use bevy::color::ColorToPacked;
    let [red, green, blue, _] = color.to_srgba().to_u8_array();
    Color32::from_rgb(red, green, blue)
}

/// What's left of a cluster once its sectors are too small for any text.
#[derive(Default)]
struct ClusterSummary {
    /// Of its sectors, on the screen.
    sum_of_positions: Vec2,
    sectors: u32,
    our_sectors: u32,
    low_energy: u32,
}

fn draw_overview(
    mut contexts: EguiContexts,
    params: OverviewParams,
    camera: Single<&Transform, With<MainCamera>>,
) -> BevyResult {
    let overview = *params.overview;
    if !overview.is_visible() {
        return Ok(());
    }

    let context = contexts.ctx_mut()?;
    let window = context.viewport_rect();
    let width_of_sector = 2.0 * SECTOR_INCIRCLE_RADIUS / overview.pixel_size();
    let mut brush = Brush {
        painter: context.layer_painter(LayerId::background()),
        scale: (width_of_sector / ORIGINAL_WIDTH).clamp(0.6, 1.4),
    };
    brush.painter.set_opacity(overview.visibility_of_sectors());

    let mut clusters = BTreeMap::<&str, ClusterSummary>::new();
    for (entity, name, sector, owner, stations, celestials, asteroids, belt) in &params.sectors {
        let offset = (sector.world_pos - camera.translation.truncate()) / overview.pixel_size();
        let center = window.center() + vec2(offset.x, -offset.y);
        let energy = params.energy_in(entity, sector, owner);
        let has_low_energy = energy.is_some_and(|x| x < LOW_ENERGY);

        if overview.visibility_of_clusters() > 0.0
            && let Some(cluster) = params.clusters.names.get(&entity)
        {
            let is_ours = owner.is_some_and(|x| params.player.owns(x));
            let cluster = clusters.entry(cluster).or_default();
            cluster.sum_of_positions += center.to_vec2();
            cluster.sectors += 1;
            cluster.our_sectors += u32::from(is_ours);
            cluster.low_energy += u32::from(is_ours && has_low_energy);
        }

        let radius = width_of_sector * sector.size.scale();
        if overview.visibility_of_sectors() == 0.0 || !window.expand(radius).contains(center) {
            continue;
        }
        let row = |y: f32| center + vec2(0.0, y * brush.scale);

        brush.draw_row(row(-50.0), vec![Part::Text(name.to_string(), TEXT_COLOR)]);

        let fields = asteroids.into_iter().flat_map(|x| x.asteroid_types());
        let belt = belt.into_iter().flat_map(|x| x.ores());
        let ores: Vec<_> = fields.chain(belt).copied().collect();
        brush.draw_row(row(-20.0), params.celestials_and_ores(celestials, &ores));

        let mut parts = Vec::new();
        let stations = stations.into_iter().flat_map(|x| x.iter());
        let stations = stations.filter_map(|x| params.stations.get(x.into()).ok());
        let stations: Vec<_> = stations.filter(|(_, on_planet, _)| !on_planet).collect();
        if let Some((owner, ..)) = stations.first() {
            let color = params.color_of(&owner.faction_id);
            parts.push(Part::icon(params.icons.station.with_color(color), 18.0));
            parts.push(Part::Text(stations.len().to_string(), TEXT_COLOR));
        }
        if let Some(energy) = energy {
            let color = if has_low_energy {
                LOW_ENERGY_COLOR
            } else {
                TEXT_COLOR
            };
            let icon = params.icons.items[&ENERGY_CELL_ITEM_ID];
            parts.push(Part::icon(icon, 18.0));
            // Nobody should think it's completely empty while there's still something left
            parts.push(Part::Text(
                format!("{:.0} %", (energy * 100.0).ceil()),
                color,
            ));
        }
        brush.draw_row(row(12.0), parts);
        brush.draw_row(row(40.0), draw_fleets(&params, entity));
    }

    brush.painter.set_opacity(overview.visibility_of_clusters());
    brush.scale = 1.0;
    draw_clusters(&brush, &params.icons, clusters, window);
    Ok(())
}

/// There's a single badge for each faction, with the name of its fleet or how many of them there are.
fn draw_fleets(params: &OverviewParams, sector: Entity) -> Vec<Part> {
    let mut factions = BTreeMap::<PersistentFactionId, Vec<&str>>::new();
    let ids = params.fleets_on_map.by_sector.get(&sector);
    for id in ids.into_iter().flatten() {
        if let Some(fleet) = params.fleets.get(*id) {
            factions.entry(fleet.owner).or_default().push(&fleet.name);
        }
    }
    let badges = factions.into_iter().map(|(owner, names)| {
        let text = match names.as_slice() {
            [name] => shorten(name),
            names => format!("{} fleets", names.len()),
        };
        Part::Badge(text, to_color32(params.color_of(&owner)))
    });
    badges.collect()
}

/// Names of fleets might be longer than what fits into a sector.
fn shorten(name: &str) -> String {
    const MAX_LENGTH: usize = 16;
    if name.chars().count() <= MAX_LENGTH {
        return name.to_string();
    }
    let start: String = name.chars().take(MAX_LENGTH - 1).collect();
    format!("{}…", start.trim_end())
}

/// Starts with the most important ones, and leaves out everything that would end up on top of them.
fn draw_clusters(
    brush: &Brush,
    icons: &UiIcons,
    clusters: BTreeMap<&str, ClusterSummary>,
    window: Rect,
) {
    const NAME_SIZE: f32 = 17.0;
    const WARNING_SIZE: f32 = 16.0;

    let mut clusters: Vec<_> = clusters.into_iter().collect();
    clusters.sort_by_key(|(name, x)| {
        std::cmp::Reverse((
            x.low_energy,
            x.our_sectors,
            x.sectors,
            std::cmp::Reverse(*name),
        ))
    });
    let mut occupied = Vec::<Rect>::new();
    for (name, cluster) in clusters {
        let center = (cluster.sum_of_positions / cluster.sectors as f32).to_pos2();
        let galley = brush.layout(name.to_string(), NAME_SIZE, TEXT_COLOR);
        let text = Rect::from_center_size(center, galley.size());
        let warning = (cluster.low_energy > 0).then(|| {
            let position = pos2(center.x, text.top() - WARNING_SIZE * 0.7);
            Rect::from_center_size(position, Vec2::splat(WARNING_SIZE * 1.5))
        });
        let area = warning.map_or(text, |x| text.union(x));
        if !window.intersects(area) || occupied.iter().any(|x| x.intersects(area)) {
            continue;
        }
        brush.draw_text(center, galley);
        occupied.push(area);
        if let Some(warning) = warning {
            let position = warning.center();
            (brush.painter).circle_filled(position, warning.width() / 2.0, LOW_ENERGY_COLOR);
            let icon = icons.items[&ENERGY_CELL_ITEM_ID].with_color(Color::WHITE);
            icon.draw(&brush.painter, position, WARNING_SIZE);
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::short("Home Defense", "Home Defense")]
    #[case::long("The really long name", "The really long…")]
    #[case::more_than_one_byte("ÄÖÜÄÖÜÄÖÜÄÖÜÄÖÜÄÖÜ", "ÄÖÜÄÖÜÄÖÜÄÖÜÄÖÜ…")]
    fn long_names_are_shortened(#[case] name: &str, #[case] expected: &str) {
        assert_eq!(expected, shorten(name));
    }
}
