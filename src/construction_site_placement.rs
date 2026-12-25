use crate::station_planner::{PlannedStation, is_anything_planned};
use bevy::app::{App, Plugin};
use bevy::input::ButtonInput;
use bevy::prelude::{
    AppExtStates, AppGizmoBuilder, BevyError, Commands, Component, DespawnOnExit, Entity,
    GizmoConfig, GizmoConfigGroup, GizmoLineConfig, GizmoLineStyle, Gizmos, IntoScheduleConfigs,
    Isometry2d, KeyCode, MouseButton, Name, NextState, OnEnter, OnExit, Query, Reflect, Res,
    ResMut, Resource, State, States, Transform, Update, Vec2, Visibility, With, Without, in_state,
};
use bevy::sprite::Sprite;
use common::components::celestials::{Planet, Star};
use common::components::{ConstantOrbit, Gate, Sector, SectorWithCelestials, Station};
use common::constants;
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::local_hex_position::LocalHexPosition;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sprite_handles::SpriteHandles;
use player_commands::{
    ConstructionSitePositionError, ConstructionSitePositions, PlayerCommand, PlayerCommandWriter,
};
use player_input::MouseCursor;

/// Plugin for placing new Construction Sites.
pub struct ConstructionSitePlacementPlugin;
impl Plugin for ConstructionSitePlacementPlugin {
    fn build(&self, app: &mut App) {
        app.insert_state(ConstructionMode::Off);
        app.init_gizmo_group::<ConstructionSitePreviewGizmos>();
        app.insert_gizmo_config(
            DottedConstructionSitePreviewGizmos,
            GizmoConfig {
                line: GizmoLineConfig {
                    style: GizmoLineStyle::Dotted,
                    width: 1.0,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        app.add_systems(
            OnEnter(ConstructionMode::On),
            spawn_construction_preview_entity,
        );
        app.add_systems(OnExit(ConstructionMode::On), remove_preview_target_position);
        app.add_systems(
            Update,
            (
                toggle_construction_mode,
                (
                    update_target_position,
                    update_preview_entity.after(update_target_position),
                    place_construction_site_on_mouse_click
                        .after(update_target_position)
                        .run_if(in_state(MouseCursorOverUiState::NotOverUI))
                        .run_if(is_anything_planned),
                )
                    .run_if(in_state(ConstructionMode::On)),
            )
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// States indicating whether we are currently in Construction Mode.
#[derive(States, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstructionMode {
    Off,
    On,
}

/// Toggles the [ConstructionMode] between [ConstructionMode::On] and [ConstructionMode::Off] when pressing a button.
fn toggle_construction_mode(
    state: Res<State<ConstructionMode>>,
    mut next_state: ResMut<NextState<ConstructionMode>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if !keys.just_pressed(KeyCode::KeyV) {
        return;
    }

    match state.get() {
        ConstructionMode::Off => {
            next_state.set(ConstructionMode::On);
        }
        ConstructionMode::On => {
            next_state.set(ConstructionMode::Off);
        }
    }
}

/// Marker component for the construction site preview entity.
#[derive(Component)]
#[component(immutable)]
struct ConstructionSitePreviewEntity {}

/// [GizmoConfigGroup] for all gizmos related to Construction Site Previews.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct ConstructionSitePreviewGizmos;

/// [GizmoConfigGroup] for all gizmos related to Construction Site Previews with dotted lines.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct DottedConstructionSitePreviewGizmos;

fn spawn_construction_preview_entity(mut commands: Commands, sprites: Res<SpriteHandles>) {
    commands.spawn((
        Name::new("Construction Site Preview"),
        ConstructionSitePreviewEntity {},
        DespawnOnExit(ConstructionMode::On),
        Sprite {
            image: sprites.station.clone(),
            color: constants::colors::INVALID_PREVIEW_COLOR,
            ..Default::default()
        },
    ));

    commands.insert_resource(PreviewTargetPosition::default());
}

fn remove_preview_target_position(mut commands: Commands) {
    commands.remove_resource::<PreviewTargetPosition>()
}

enum PreviewGizmos {
    PolarRadius { radius: f32 },
}

#[derive(Resource)]
struct PreviewTargetPosition {
    /// The global position of the preview. None if the mouse isn't pointing at anything.
    pub world_pos: Option<Vec2>,
    /// None if this isn't within any sector.
    pub sector_pos: Option<LocalHexPosition>,
    pub position_state: Result<(), ConstructionSitePositionError>,
    pub gizmos: Vec<PreviewGizmos>,
}

impl Default for PreviewTargetPosition {
    fn default() -> Self {
        PreviewTargetPosition {
            world_pos: None,
            sector_pos: None,
            position_state: Err(ConstructionSitePositionError::NotWithinSector),
            gizmos: Vec::default(),
        }
    }
}

/// Updates the color and position of all entities marked with a [ConstructionSitePreviewEntity].
#[allow(clippy::type_complexity)]
fn update_preview_entity(
    preview_target: Res<PreviewTargetPosition>,
    mut preview_query: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            With<ConstructionSitePreviewEntity>,
            Without<Station>,
            Without<Gate>,
            Without<Planet>,
            Without<Star>,
        ),
    >,
    mut gizmos: Gizmos<ConstructionSitePreviewGizmos>,
    mut gizmos_dotted: Gizmos<DottedConstructionSitePreviewGizmos>,
) -> Result<(), BevyError> {
    let (mut preview_transform, mut preview_sprite, mut preview_visibility) =
        preview_query.single_mut()?;

    let Some(world_pos) = preview_target.world_pos else {
        *preview_visibility = Visibility::Hidden;
        return Ok(());
    };

    if let Err(ConstructionSitePositionError::TooCloseTo(conflicts)) =
        &preview_target.position_state
    {
        for pos in conflicts {
            gizmos.circle_2d(
                Isometry2d::from_translation(*pos),
                constants::STATION_GATE_PLANET_RADIUS,
                constants::colors::INVALID_PREVIEW_COLOR,
            );
        }
    }

    *preview_visibility = Visibility::Visible;

    let color = if preview_target.position_state.is_ok() {
        constants::colors::VALID_PREVIEW_COLOR
    } else {
        constants::colors::INVALID_PREVIEW_COLOR
    };

    preview_sprite.color = color;

    preview_transform.translation = world_pos.extend(constants::z_layers::TRANSPARENT_PREVIEW_ITEM);
    gizmos.circle_2d(
        Isometry2d::from_translation(world_pos),
        constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
        color,
    );

    let Some(sector_pos) = &preview_target.sector_pos else {
        return Ok(());
    };

    let sector_center = world_pos - sector_pos.local_position;
    for gizmo in preview_target.gizmos.iter() {
        match gizmo {
            PreviewGizmos::PolarRadius { radius } => {
                gizmos.circle_2d(
                    Isometry2d::from_translation(sector_center),
                    *radius,
                    constants::colors::ORBIT_PREVIEW_COLOR,
                );

                gizmos_dotted.circle_2d(
                    Isometry2d::from_translation(sector_center),
                    radius + constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
                    constants::colors::ORBIT_PREVIEW_COLOR,
                );
                gizmos_dotted.circle_2d(
                    Isometry2d::from_translation(sector_center),
                    radius - constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
                    constants::colors::ORBIT_PREVIEW_COLOR,
                );
            }
        }
    }

    Ok(())
}

/// Creates a new Construction Site when the player clicks the left mouse button.
fn place_construction_site_on_mouse_click(
    mouse: Res<ButtonInput<MouseButton>>,
    preview_target: Res<PreviewTargetPosition>,
    planned_station: Res<PlannedStation>,
    mut player_commands: PlayerCommandWriter,
) {
    if mouse.just_pressed(MouseButton::Left)
        && preview_target.position_state.is_ok()
        && let Some(position) = &preview_target.sector_pos
    {
        player_commands.send(PlayerCommand::PlaceConstructionSite {
            position: position.clone(),
            name: planned_station.name().to_string(),
            build_order: planned_station.build_order.clone(),
        });
    }
}

/// Updates the [PreviewTargetPosition] resource before any of the systems depending on it are run.
fn update_target_position(
    mut preview_target: ResMut<PreviewTargetPosition>,
    mouse_cursor: Res<MouseCursor>,
    all_sectors: Query<(&Sector, Option<&SectorWithCelestials>)>,
    orbiting_objects: Query<&ConstantOrbit>,
    construction_site_positions: ConstructionSitePositions,
) {
    preview_target.gizmos.clear();
    preview_target.world_pos = mouse_cursor.world_space;
    preview_target.sector_pos = None;
    preview_target.position_state = Err(ConstructionSitePositionError::NotWithinSector);

    let Some(sector_pos) = &mouse_cursor.sector_space else {
        return;
    };

    let (sector, sector_with_celestials) = all_sectors
        .get(sector_pos.sector_position.sector.into())
        .expect("Sector Position within mouse sector pos should always be valid!");

    let local_target_pos = if sector_with_celestials.is_some() {
        let polar = calculate_snapped_polar_coordinates(
            &collect_blocking_sector_entities(sector, sector_with_celestials),
            sector_pos.sector_position.local_position,
            &orbiting_objects,
        );
        preview_target.gizmos.push(PreviewGizmos::PolarRadius {
            radius: polar.radial_distance,
        });
        polar.to_cartesian()
    } else {
        sector_pos.sector_position.local_position
    };

    let position = LocalHexPosition::new(sector.coordinate, local_target_pos);
    preview_target.world_pos = Some(construction_site_positions.to_global_position(&position));
    preview_target.position_state = construction_site_positions.validate(&position);
    preview_target.sector_pos = Some(position);
}

fn collect_blocking_sector_entities(
    sector: &Sector,
    sector_celestials: Option<&SectorWithCelestials>,
) -> Vec<Entity> {
    let mut blocking_celestials: Vec<Entity> = sector
        .stations
        .iter()
        .map(Entity::from)
        .chain(sector.gates.iter().map(|x| Entity::from(x.1.from)))
        .collect();

    if let Some(sector_celestials) = sector_celestials {
        blocking_celestials.extend(sector_celestials.planets.iter().map(Entity::from));
        blocking_celestials.extend(sector_celestials.stars.iter().map(Entity::from));
        blocking_celestials.extend(sector_celestials.gas_giants.iter().map(Entity::from));
    }

    blocking_celestials
}

/// Calculates the polar coordinates for our new station within a sector with orbit mechanics
fn calculate_snapped_polar_coordinates(
    sector_celestials: &Vec<Entity>,
    local_pos: Vec2,
    orbiting_objects: &Query<&ConstantOrbit>,
) -> PolarCoordinates {
    let desired_polar_pos = PolarCoordinates::from_cartesian(&local_pos);

    let mut closest_position = None;
    let mut closest_distance = f32::MAX;
    for entity in sector_celestials {
        let Ok(orbit) = orbiting_objects.get(*entity) else {
            // Must be the star
            continue;
        };

        let orbit_distance = orbit.polar_coordinates.radial_distance;
        let min = orbit_distance - constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
        let max = orbit_distance + constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;

        let snap = desired_polar_pos.radial_distance > min - constants::STATION_GATE_PLANET_RADIUS
            && desired_polar_pos.radial_distance < max + constants::STATION_GATE_PLANET_RADIUS;
        if snap {
            let distance_to_orbit = (orbit_distance - desired_polar_pos.radial_distance).abs();
            if distance_to_orbit < closest_distance {
                closest_distance = distance_to_orbit;
                closest_position = Some(PolarCoordinates {
                    angle: desired_polar_pos.angle,
                    radial_distance: orbit_distance,
                });
            }
        } else {
            continue;
        }
    }

    closest_position.unwrap_or(desired_polar_pos)
}
