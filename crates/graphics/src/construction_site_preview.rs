use crate::{SpriteHandles, overview, z_layers};
use bevy::app::{App, Plugin, Update};
use bevy::prelude::{
    AppGizmoBuilder, BevyError, Commands, Component, DespawnOnExit, GizmoConfig, GizmoConfigGroup,
    GizmoLineConfig, GizmoLineStyle, Gizmos, IntoScheduleConfigs, Isometry2d, Name, OnEnter, Query,
    Reflect, Res, Sprite, State, Transform, Visibility, With, in_state, not,
};
use common::constants;
use common::states::ApplicationState;
use player_input::{ConstructionMode, ConstructionSiteTarget, ConstructionSiteTargetSystems};

/// Shows where the next construction site would be placed, and what's in the way.
pub struct ConstructionSitePreviewPlugin;
impl Plugin for ConstructionSitePreviewPlugin {
    fn build(&self, app: &mut App) {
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
        app.add_systems(OnEnter(ConstructionMode::On), spawn_preview);
        app.add_systems(OnEnter(ConstructionMode::EvilGate), spawn_preview);
        app.add_systems(
            Update,
            update_preview
                .after(ConstructionSiteTargetSystems)
                .run_if(not(in_state(ConstructionMode::Off)))
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Marker component for the construction site preview entity.
#[derive(Component)]
#[component(immutable)]
struct ConstructionSitePreview {}

/// [GizmoConfigGroup] for all gizmos related to Construction Site Previews.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct ConstructionSitePreviewGizmos;

/// [GizmoConfigGroup] for all gizmos related to Construction Site Previews with dotted lines.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct DottedConstructionSitePreviewGizmos;

fn spawn_preview(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    mode: Res<State<ConstructionMode>>,
) {
    let sprite = match mode.get() {
        ConstructionMode::EvilGate => &sprites.gate,
        _ => &sprites.station,
    };
    commands.spawn((
        Name::new("Construction Site Preview"),
        ConstructionSitePreview {},
        DespawnOnExit(mode.get().clone()),
        overview::all_layers(),
        sprite.create_sprite(constants::colors::INVALID_PREVIEW_COLOR),
    ));
}

/// Updates the color and position of the [ConstructionSitePreview], and draws everything around it.
fn update_preview(
    target: Res<ConstructionSiteTarget>,
    mut preview: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        With<ConstructionSitePreview>,
    >,
    mut gizmos: Gizmos<ConstructionSitePreviewGizmos>,
    mut gizmos_dotted: Gizmos<DottedConstructionSitePreviewGizmos>,
) -> Result<(), BevyError> {
    let (mut transform, mut sprite, mut visibility) = preview.single_mut()?;

    let Some(world_pos) = target.world_pos else {
        *visibility = Visibility::Hidden;
        return Ok(());
    };

    *visibility = Visibility::Visible;

    let color = if target.is_valid() {
        constants::colors::VALID_PREVIEW_COLOR
    } else {
        constants::colors::INVALID_PREVIEW_COLOR
    };

    sprite.color = color;

    transform.translation = world_pos.extend(z_layers::TRANSPARENT_PREVIEW_ITEM);
    gizmos.circle_2d(
        Isometry2d::from_translation(world_pos),
        constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
        color,
    );

    let Some(sector_pos) = &target.sector_pos else {
        return Ok(());
    };

    let sector_center = world_pos - sector_pos.local_position;
    for obstacle in target.conflicts() {
        gizmos.circle_2d(
            Isometry2d::from_translation(sector_center + obstacle.local_position),
            obstacle.radius,
            constants::colors::INVALID_PREVIEW_COLOR,
        );
    }

    if let Some(belt) = target.conflicting_belt() {
        for border in belt.borders() {
            gizmos.circle_2d(
                Isometry2d::from_translation(sector_center),
                border,
                constants::colors::INVALID_PREVIEW_COLOR,
            );
        }
    }

    if let Some(radius) = target.orbit_radius {
        gizmos.circle_2d(
            Isometry2d::from_translation(sector_center),
            radius,
            constants::colors::ORBIT_PREVIEW_COLOR,
        );

        for border in [
            radius + constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
            radius - constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
        ] {
            gizmos_dotted.circle_2d(
                Isometry2d::from_translation(sector_center),
                border,
                constants::colors::ORBIT_PREVIEW_COLOR,
            );
        }
    }

    Ok(())
}
