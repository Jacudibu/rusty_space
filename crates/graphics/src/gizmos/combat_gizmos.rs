//! Everything the simulation does with guns happens within a single tick. This is what it looks like afterwards.

use crate::{SpriteHandles, overview};
use bevy::app::{App, Plugin, Update};
use bevy::color::{Alpha, Color, Srgba};
use bevy::math::Vec2;
use bevy::prelude::{
    AppGizmoBuilder, GizmoConfig, GizmoConfigGroup, GizmoLineConfig, Gizmos, Has,
    IntoScheduleConfigs, MessageReader, OnExit, Or, Query, Reflect, Res, ResMut, Resource, Time,
    Transform, Vec3, With, Without, in_state,
};
use common::components::{
    Health, InSector, IsDocked, OnPlanet, Sector, SelectableEntity, Ship, Station,
};
use common::events::ShotWasFiredEvent;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::SimulationTime;
use common::states::ApplicationState;
use game_data::{GunKind, ShipHullManifest};
use std::time::Duration;

pub(crate) struct CombatGizmoPlugin;
impl Plugin for CombatGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShotWasFiredEvent>();
        app.init_resource::<VisibleShots>();
        let config = GizmoConfig {
            line: GizmoLineConfig {
                width: 2.0,
                ..Default::default()
            },
            ..Default::default()
        };
        app.insert_gizmo_config(ShotGizmos, config.clone());
        app.insert_gizmo_config(HealthGizmos, config);
        app.add_systems(
            Update,
            (
                add_shots,
                draw_shots,
                // There might be lots of ships with a health bar
                draw_health.run_if(overview::details_are_visible),
            )
                .chain()
                .run_if(in_state(ApplicationState::InGame)),
        );
        app.add_systems(
            OnExit(ApplicationState::InGame),
            |mut shots: ResMut<VisibleShots>| shots.0.clear(),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct HealthGizmos;

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct ShotGizmos;

/// How long the burst of a missile is visible, once it has hit something.
const BURST_DURATION: f32 = 0.2;
const BURST_RADIUS: f32 = 6.0;

const HEALTH_BAR_HEIGHT: f32 = 1.5;
/// The share of the hull that's covered by the bar.
const HULL_COLOR: Srgba = Srgba::rgb(0.3, 0.9, 0.3);
const LOW_HULL_COLOR: Srgba = Srgba::rgb(1.0, 0.25, 0.2);
const SHIELD_COLOR: Srgba = Srgba::rgb(0.35, 0.65, 1.0);
const MISSING_COLOR: Srgba = Srgba::new(0.3, 0.3, 0.3, 0.7);

/// The red, green and blue parts of the color of its shots.
pub const fn color_of_gun(kind: GunKind) -> [u8; 3] {
    match kind {
        GunKind::Beam => [0x5c, 0xc8, 0xff],
        GunKind::Kinetic => [0xff, 0xd2, 0x4a],
        GunKind::Explosive => [0xff, 0x7a, 0x4a],
    }
}

/// How long it takes a shot to get from one ship to the other, in seconds. Beams don't move, they are just visible for that long.
fn duration_of(kind: GunKind) -> f32 {
    match kind {
        GunKind::Beam => 0.25,
        GunKind::Kinetic => 0.2,
        GunKind::Explosive => 0.6,
    }
}

#[derive(Resource, Default)]
struct VisibleShots(Vec<VisibleShot>);

struct VisibleShot {
    from: Vec2,
    to: Vec2,
    kind: GunKind,
    age: Duration,
}

fn add_shots(
    mut events: MessageReader<ShotWasFiredEvent>,
    mut shots: ResMut<VisibleShots>,
    shooters: Query<(Option<&Ship>, Has<OnPlanet>, &Transform)>,
    sectors: Query<&Sector>,
    sprites: Res<SpriteHandles>,
    configurations: Res<ShipConfigurationManifest>,
    hulls: Res<ShipHullManifest>,
) {
    for event in events.read() {
        // Both of them might have destroyed each other
        let (Ok((ship, is_colony, transform)), Ok(sector)) = (
            shooters.get(event.shooter.into()),
            sectors.get(event.hit_at.sector.into()),
        ) else {
            continue;
        };
        let to = sector.world_pos + event.hit_at.local_position;
        let gun = ship
            .and_then(|x| configurations.get_by_id(&x.config_id()))
            .and_then(|configuration| {
                let hull = configuration.design.hull;
                let slot = hulls.get(&hull)?.slots.get(event.slot)?;
                let offset = slot.position - sprites.ship_hulls[&hull].size / 2.0;
                // The y axis of images points downwards
                Some(Vec3::new(offset.x, -offset.y, 0.0))
            });
        let from = match gun {
            Some(gun) => transform.transform_point(gun).truncate(),
            None => {
                let radius = if is_colony {
                    SelectableEntity::Celestial.radius()
                } else {
                    sprites.station.size.min_element() / 2.0
                };
                position_of_turret(transform.translation.truncate(), radius, event.slot, to)
            }
        };
        shots.0.push(VisibleShot {
            from,
            to,
            kind: event.kind,
            age: Duration::ZERO,
        });
    }
}

/// Nobody knows where exactly the turrets of a station are. They are spread out over the side that faces the target, so it's
/// visible that there are several of them.
fn position_of_turret(center: Vec2, radius: f32, index: usize, target: Vec2) -> Vec2 {
    const POSITIONS: usize = 7;
    /// To both sides, in radians.
    const SPREAD: f32 = 1.0;
    let side = (index % POSITIONS) as f32 / (POSITIONS - 1) as f32 * 2.0 - 1.0;
    let direction = (target - center).normalize_or(Vec2::Y);
    center + Vec2::from_angle(side * SPREAD).rotate(direction) * radius * 0.8
}

fn draw_shots(mut gizmos: Gizmos<ShotGizmos>, mut shots: ResMut<VisibleShots>, time: Res<Time>) {
    for shot in &mut shots.0 {
        let [r, g, b] = color_of_gun(shot.kind);
        let color = Color::srgb_u8(r, g, b);
        let duration = duration_of(shot.kind);
        let age = shot.age.as_secs_f32();
        let progress = age / duration;
        let trail = |length: f32| {
            let position = |x: f32| shot.from.lerp(shot.to, x.clamp(0.0, 1.0));
            (position(progress - length), position(progress))
        };
        match shot.kind {
            GunKind::Beam => gizmos.line_2d(shot.from, shot.to, color.with_alpha(1.0 - progress)),
            GunKind::Kinetic => {
                let (start, end) = trail(0.2);
                gizmos.line_2d(start, end, color);
            }
            GunKind::Explosive if progress < 1.0 => {
                let (start, end) = trail(0.08);
                gizmos.line_2d(start, end, color);
            }
            GunKind::Explosive => {
                let progress = (age - duration) / BURST_DURATION;
                let color = color.with_alpha(1.0 - progress);
                gizmos.circle_2d(shot.to, BURST_RADIUS * progress, color);
            }
        }
        shot.age += time.delta();
    }
    shots.0.retain(|x| {
        let burst = match x.kind {
            GunKind::Explosive => BURST_DURATION,
            GunKind::Beam | GunKind::Kinetic => 0.0,
        };
        x.age.as_secs_f32() < duration_of(x.kind) + burst
    });
}

/// Only those who have been damaged need one, and only while they are visible.
/// The bar stays above the ship, no matter where it's facing.
#[allow(clippy::type_complexity)]
fn draw_health(
    mut gizmos: Gizmos<HealthGizmos>,
    everyone: Query<
        (Option<&Ship>, Has<OnPlanet>, &Health, &Transform),
        (
            Or<(With<InSector<Ship>>, With<InSector<Station>>)>,
            Without<IsDocked>,
        ),
    >,
    simulation_time: Res<SimulationTime>,
    sprites: Res<SpriteHandles>,
    configurations: Res<ShipConfigurationManifest>,
) {
    let now = simulation_time.now();
    for (ship, is_colony, health, transform) in &everyone {
        let shield = health.shield(now);
        if health.hull() == health.max_hull() && shield == health.max_shield() {
            continue;
        }
        let configuration = ship.and_then(|x| configurations.get_by_id(&x.config_id()));
        let size = match configuration {
            Some(configuration) => sprites.ship_hulls[&configuration.design.hull].size,
            // Those are on top of their planet
            None if is_colony => Vec2::splat(2.0 * SelectableEntity::Celestial.radius()),
            None => sprites.station.size,
        };
        let width = size.x;
        let left = transform.translation.truncate()
            + Vec2::new(-width / 2.0, size.max_element() / 2.0 + 2.0);

        let hull = health.hull() as f32 / health.max_hull() as f32;
        let hull_color = if hull < 0.3 {
            LOW_HULL_COLOR
        } else {
            HULL_COLOR
        };
        let mut draw = |row: f32, share: f32, color: Srgba| {
            let left = left + Vec2::Y * row * HEALTH_BAR_HEIGHT;
            let middle = left + Vec2::X * width * share;
            gizmos.line_2d(left, middle, color);
            gizmos.line_2d(middle, left + Vec2::X * width, MISSING_COLOR);
        };
        draw(0.0, hull, hull_color);
        if health.max_shield() > 0 {
            draw(
                1.0,
                shield as f32 / health.max_shield() as f32,
                SHIELD_COLOR,
            );
        }
    }
}
