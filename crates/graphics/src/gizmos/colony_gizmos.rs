use bevy::app::{App, Plugin, Update};
use bevy::math::{Isometry2d, Rot2};
use bevy::prelude::{
    AppGizmoBuilder, GizmoConfig, GizmoConfigGroup, GizmoLineConfig, GizmoLineStyle, Gizmos, Query,
    Reflect, Res, Transform, With,
};
use common::components::{
    ConstructionSite, Faction, FoundingDeadline, OnPlanet, Owner, SelectableEntity,
    StationExtensions,
};
use common::types::entity_id_map::FactionIdMap;
use game_data::ConstructableModules;
use std::f32::consts::TAU;

pub(crate) struct ColonyGizmoPlugin;
impl Plugin for ColonyGizmoPlugin {
    fn build(&self, app: &mut App) {
        let line = |style| GizmoConfig {
            line: GizmoLineConfig {
                width: 2.0,
                style,
                ..Default::default()
            },
            ..Default::default()
        };
        let dashed = GizmoLineStyle::Dashed {
            gap_scale: 3.0,
            line_scale: 3.0,
        };
        app.insert_gizmo_config(FoundingGizmos, line(dashed));
        app.insert_gizmo_config(ColonyGizmos, line(GizmoLineStyle::Solid));
        app.add_systems(Update, (draw_new_colonies, draw_owners));
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct FoundingGizmos;

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct ColonyGizmos;

/// How far away the circle of new colonies is.
const DISTANCE_TO_PLANET: f32 = 6.0;
/// How far away the one around finished colonies is.
const DISTANCE_TO_OWNED_PLANET: f32 = 2.5;

/// Everyone is able to see who has already settled on a planet.
fn draw_owners(
    mut gizmos: Gizmos<ColonyGizmos>,
    colonies: Query<(&StationExtensions, &Owner, &Transform), With<OnPlanet>>,
    factions: Query<&Faction>,
    faction_ids: Option<Res<FactionIdMap>>,
) {
    let radius = SelectableEntity::Celestial.radius() + DISTANCE_TO_OWNED_PLANET;
    for (extensions, owner, transform) in &colonies {
        let faction = faction_ids.as_ref();
        let faction = faction.and_then(|x| x.get_entity(&owner.faction_id));
        if let Some(faction) = faction.and_then(|x| factions.get(x.into()).ok())
            && extensions.has_spaceport()
        {
            let center = transform.translation.truncate();
            gizmos.circle_2d(center, radius, faction.faction_color);
        }
    }
}

/// Whoever is about to settle on a planet draws a dashed circle around it, which fills up clockwise from the top.
fn draw_new_colonies(
    mut dashed: Gizmos<FoundingGizmos>,
    mut solid: Gizmos<ColonyGizmos>,
    sites: Query<(&ConstructionSite, &FoundingDeadline, &Transform)>,
    owners: Query<&Owner>,
    factions: Query<&Faction>,
    faction_ids: Option<Res<FactionIdMap>>,
    modules: ConstructableModules,
) {
    let radius = SelectableEntity::Celestial.radius() + DISTANCE_TO_PLANET;
    for (site, deadline, transform) in &sites {
        let owner = owners.get(site.station.into()).ok();
        let faction = owner.zip(faction_ids.as_ref());
        let faction = faction.and_then(|(owner, ids)| ids.get_entity(&owner.faction_id));
        let Some(faction) = faction.and_then(|x| factions.get(x.into()).ok()) else {
            continue;
        };

        let angle = deadline.progress(site, &modules) * TAU;
        let center = transform.translation.truncate();
        let color = faction.faction_color;
        // Arcs go counterclockwise, starting at the top
        let end_of_progress = Isometry2d::new(center, Rot2::radians(-angle));
        solid.arc_2d(end_of_progress, angle, radius, color);
        dashed.arc_2d(
            Isometry2d::from_translation(center),
            TAU - angle,
            radius,
            color,
        );
    }
}
