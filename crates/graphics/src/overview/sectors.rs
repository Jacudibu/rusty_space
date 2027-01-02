//! Covers every sector with a hexagon in the color of its owner, and shakes those with a fight.

use super::fights::{self, Fights};
use super::overview_layer;
use crate::gizmos::SectorOutline;
use crate::z_layers;
use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle, RenderAssetUsages};
use bevy::camera::ClearColor;
use bevy::color::{Alpha, Color, Mix};
use bevy::math::{FloatExt, Vec2};
use bevy::mesh::{Indices, Mesh, Mesh2d, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    Added, ChildOf, Commands, Component, Entity, IntoScheduleConfigs, Name, OnExit, Or, Query, Res,
    ResMut, Resource, Time, Transform, Vec3, Visibility, With, in_state,
};
use bevy::sprite_render::{AlphaMode2d, ColorMaterial, MeshMaterial2d};
use common::components::{Faction, Owner, Sector};
use common::constants::{NEUTRAL_COLOR, SECTOR_SIZE};
use common::states::ApplicationState;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_size::SectorSize;
use player_input::MapOverview;

/// How much of the color of its owner is visible. There isn't any text in front of it once there are only clusters left,
/// and sectors are a lot smaller by then, so the color has to be stronger.
const SECTOR_TINT: f32 = 0.14;
const CLUSTER_TINT: f32 = 0.5;
/// Compared to sectors with an owner.
const NEUTRAL_TINT: f32 = 0.25;

/// How far the largest fights shake a sector, in pixels.
const MAX_SHAKE: f32 = 7.0;
/// Compared to the size of the sector. That's less than the value above once sectors are tiny.
const MAX_RELATIVE_SHAKE: f32 = 0.08;

pub struct SectorOverviewPlugin;
impl Plugin for SectorOverviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SectorMaterials>();
        app.add_systems(
            Update,
            (cover_new_sectors, change_color, shake_sectors)
                .chain()
                .run_if(in_state(ApplicationState::InGame)),
        );
        app.add_systems(
            OnExit(ApplicationState::InGame),
            |mut materials: ResMut<SectorMaterials>| *materials = SectorMaterials::default(),
        );
    }
}

/// The hexagon in front of the sector this is a child of.
#[derive(Component)]
struct SectorCover;

/// One for every owner, so there's only a handful of them no matter how large the map is.
#[derive(Resource, Default)]
struct SectorMaterials {
    mesh: Option<Handle<Mesh>>,
    materials: HashMap<Option<PersistentFactionId>, Handle<ColorMaterial>>,
}

fn create_mesh(layout: &MapLayout) -> Mesh {
    let corners = layout
        .edges_of(SectorSize::NORMAL)
        .map(|[corner, _]| corner);
    let positions = corners.map(|x| [x.x, x.y, 0.0]).to_vec();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32((1..5).flat_map(|i| [0, i, i + 1]).collect()))
}

fn cover_new_sectors(
    mut commands: Commands,
    layout: Res<MapLayout>,
    mut shared: ResMut<SectorMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    new_sectors: Query<(Entity, &Name, &Sector), Added<Sector>>,
) {
    for (entity, name, sector) in &new_sectors {
        let mesh = shared
            .mesh
            .get_or_insert_with(|| meshes.add(create_mesh(&layout)));
        // Its children wouldn't be visible otherwise
        commands.entity(entity).insert(Visibility::default());
        commands.spawn((
            Name::new(format!("{name} (Overview)")),
            SectorCover,
            Mesh2d(mesh.clone()),
            Transform::from_xyz(0.0, 0.0, z_layers::OVERVIEW_SECTOR)
                .with_scale(Vec3::splat(sector.size.scale())),
            overview_layer(),
            ChildOf(entity),
        ));
    }
}

/// There are only a few hundred sectors at most, so this just looks at all of them while they are visible.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn change_color(
    overview: Res<MapOverview>,
    background: Res<ClearColor>,
    factions: Query<&Faction>,
    owners: Query<&Owner, With<Sector>>,
    mut covers: Query<
        (Entity, &ChildOf, Option<&mut MeshMaterial2d<ColorMaterial>>),
        With<SectorCover>,
    >,
    mut shared: ResMut<SectorMaterials>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    if !overview.is_visible() {
        return;
    }

    let neutral = (None, NEUTRAL_COLOR, NEUTRAL_TINT);
    let factions = factions
        .iter()
        .map(|x| (Some(x.faction_id), x.faction_color, 1.0));
    for (owner, color, strength) in factions.chain([neutral]) {
        let tint = SECTOR_TINT.lerp(CLUSTER_TINT, overview.visibility_of_clusters()) * strength;
        let color = (background.0.to_srgba().mix(&color.to_srgba(), tint))
            .with_alpha(overview.visibility());
        let material = (shared.materials.entry(owner))
            .or_insert_with(|| materials.add(create_material(Color::NONE)));
        if materials
            .get(&*material)
            .is_some_and(|x| x.color != color.into())
            && let Some(mut material) = materials.get_mut(&*material)
        {
            material.color = color.into();
        }
    }

    for (cover, parent, current) in &mut covers {
        let owner = owners.get(parent.parent()).ok().map(|x| x.faction_id);
        let Some(material) = shared.materials.get(&owner) else {
            continue;
        };
        match current {
            Some(mut current) => {
                if current.0 != *material {
                    current.0 = material.clone();
                }
            }
            None => {
                let material = MeshMaterial2d(material.clone());
                commands.entity(cover).insert(material);
            }
        }
    }
}

fn create_material(color: Color) -> ColorMaterial {
    ColorMaterial {
        color,
        alpha_mode: AlphaMode2d::Blend,
        ..Default::default()
    }
}

/// Only moves the hexagon and its outline, which is visible on every zoom level. Everything else has to stay readable.
#[allow(clippy::type_complexity)]
fn shake_sectors(
    overview: Res<MapOverview>,
    fights: Res<Fights>,
    time: Res<Time>,
    sectors: Query<&Sector>,
    mut hexagons: Query<(&ChildOf, &mut Transform), Or<(With<SectorCover>, With<SectorOutline>)>>,
) {
    for (parent, mut transform) in &mut hexagons {
        let sector = parent.parent();
        let strength = fights.strength(sector.into());
        let offset = match sectors.get(sector) {
            Ok(sector) if strength > 0.0 => {
                let limit = MAX_RELATIVE_SHAKE * SECTOR_SIZE * sector.size.scale();
                let distance = (MAX_SHAKE * overview.pixel_size()).min(limit);
                // Neighbors shouldn't move in the same way
                let seed = sector.world_pos.element_sum();
                strength * distance * fights::shake(time.elapsed_secs_wrapped(), seed)
            }
            _ => Vec2::ZERO,
        };
        if transform.translation.truncate() != offset {
            transform.translation = offset.extend(transform.translation.z);
        }
    }
}
