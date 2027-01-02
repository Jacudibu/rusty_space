use crate::overview;
use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::gizmos::GizmoAsset;
use bevy::prelude::{
    Added, Assets, Changed, ChildOf, Color, Commands, Component, Entity, Gizmo, Handle,
    IntoScheduleConfigs, Name, OnEnter, Query, RemovedComponents, Res, ResMut, Resource, Transform,
    Update, Vec3, With, in_state,
};
use common::components::{Faction, Owner, Sector};
use common::constants;
use common::constants::BevyResult;
use common::states::ApplicationState;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_size::SectorSize;
use std::collections::HashMap;

pub struct SectorGizmoPlugin;
impl Plugin for SectorGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(ApplicationState::InGame), initialize_cache);
        app.add_systems(
            Update,
            (spawn_retained_sector_outlines, update_sector_outlines)
                .chain()
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// The border of the sector this is a child of, in the color of its owner.
#[derive(Component)]
pub(crate) struct SectorOutline;

/// Holds the individually colored AssetHandles for sector outlines, one per faction.
#[derive(Resource)]
struct SectorFactionColorSectorAssetGizmoCache {
    pub neutral: Handle<GizmoAsset>,
    pub faction_assets: HashMap<PersistentFactionId, Handle<GizmoAsset>>,
}

impl SectorFactionColorSectorAssetGizmoCache {
    fn get(&self, owner: Option<&Owner>) -> Handle<GizmoAsset> {
        let handle = match owner {
            Some(owner) => self
                .faction_assets
                .get(&owner.faction_id)
                .expect("Faction gizmo should have been generated when entering the game!"),
            None => &self.neutral,
        };
        handle.clone()
    }
}

fn initialize_cache(
    factions: Query<&Faction>,
    layout: Res<MapLayout>,
    mut gizmo_assets: ResMut<Assets<GizmoAsset>>,
    mut commands: Commands,
) {
    let neutral = gizmo_assets.add(generate_sector_outline_gizmo_asset(
        &layout,
        constants::NEUTRAL_COLOR,
    ));

    let mut handles = HashMap::new();
    for x in factions {
        handles.insert(
            x.faction_id,
            gizmo_assets.add(generate_sector_outline_gizmo_asset(
                &layout,
                x.faction_color,
            )),
        );
    }

    commands.insert_resource(SectorFactionColorSectorAssetGizmoCache {
        neutral,
        faction_assets: handles,
    })
}

/// All sectors share the same few assets, they are scaled to the right size.
fn generate_sector_outline_gizmo_asset(layout: &MapLayout, color: Color) -> GizmoAsset {
    let mut gizmo = GizmoAsset::default();
    for edge in layout.edges_of(SectorSize::NORMAL) {
        gizmo.line_2d(edge[0], edge[1], color);
    }
    gizmo
}

/// There might be new sectors at any time.
fn spawn_retained_sector_outlines(
    sectors: Query<(Entity, &Sector, Option<&Owner>), Added<Sector>>,
    mut commands: Commands,
    gizmos: Res<SectorFactionColorSectorAssetGizmoCache>,
) -> BevyResult {
    for (entity, sector, owner) in sectors.iter() {
        commands
            .entity(entity)
            .insert(Transform::from_translation(sector.world_pos.extend(0.0)));
        commands
            .spawn((
                Name::new(format!(
                    "Sector [{}/{}] Outline",
                    sector.coordinate.x, sector.coordinate.y
                )),
                SectorOutline,
                overview::all_layers(),
                Gizmo {
                    handle: gizmos.get(owner),
                    ..Default::default()
                },
                Transform::from_scale(Vec3::splat(sector.size.scale())),
            ))
            .insert(ChildOf(entity));
    }

    Ok(())
}

/// Sectors might change hands at any time.
fn update_sector_outlines(
    sectors: Query<Option<&Owner>, With<Sector>>,
    new_owners: Query<Entity, (With<Sector>, Changed<Owner>)>,
    mut lost_owners: RemovedComponents<Owner>,
    mut outlines: Query<(&ChildOf, &mut Gizmo), With<SectorOutline>>,
    gizmos: Res<SectorFactionColorSectorAssetGizmoCache>,
) {
    let changed: EntityHashSet = new_owners.iter().chain(lost_owners.read()).collect();
    if changed.is_empty() {
        return;
    }
    for (ChildOf(sector), mut gizmo) in &mut outlines {
        if changed.contains(sector)
            && let Ok(owner) = sectors.get(*sector)
        {
            gizmo.handle = gizmos.get(owner);
        }
    }
}
