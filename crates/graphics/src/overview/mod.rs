//! What the map looks like from far away. [MapOverview] decides when that is.
//!
//! Everything we usually draw is on [DETAILS]. It doesn't get touched while zooming out, which would take forever with lots
//! of ships. Instead, every sector is covered by a hexagon, and once nobody can look through them anymore, the camera
//! doesn't even try to draw whatever is behind.

mod fights;
mod sectors;
mod ship_dots;

pub use ship_dots::{DotMaterial, ShipDots};
#[cfg(test)]
pub(crate) use ship_dots::{DotUniform, add_dot_shader};

use crate::gizmos;
use bevy::app::{App, Plugin, Update};
use bevy::camera::visibility::RenderLayers;
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    Commands, DetectChanges, Entity, GizmoConfigStore, IntoScheduleConfigs, Local, Query, Res,
    ResMut, With, in_state,
};
use common::states::ApplicationState;
use player_input::{MainCamera, MapOverview};
use std::any::TypeId;

/// Bevy draws everything in here, unless told otherwise.
const DETAILS: usize = 0;
const OVERVIEW: usize = 1;

/// Only visible from far away.
fn overview_layer() -> RenderLayers {
    RenderLayers::layer(OVERVIEW)
}

/// Visible on every zoom level.
pub(crate) fn all_layers() -> RenderLayers {
    RenderLayers::from_layers(&[DETAILS, OVERVIEW])
}

pub struct OverviewPlugin;
impl Plugin for OverviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapOverview>();
        app.add_plugins((
            fights::FightPlugin,
            sectors::SectorOverviewPlugin,
            ship_dots::ShipDotPlugin,
        ));
        app.add_systems(
            Update,
            (choose_visible_layers, fade_lines).run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Whether anyone is able to see what's usually on the map.
pub(crate) fn details_are_visible(overview: Option<Res<MapOverview>>) -> bool {
    overview.is_none_or(|x| !x.hides_details())
}

fn choose_visible_layers(
    mut commands: Commands,
    overview: Res<MapOverview>,
    cameras: Query<(Entity, Option<&RenderLayers>), With<MainCamera>>,
) {
    let layers = if overview.hides_details() {
        overview_layer()
    } else if overview.is_visible() {
        all_layers()
    } else {
        RenderLayers::layer(DETAILS)
    };
    for (camera, current) in &cameras {
        if current != Some(&layers) {
            commands.entity(camera).insert(layers.clone());
        }
    }
}

/// Lines are always in front of everything else, so they can't be covered. Those that are part of the details get thinner
/// instead, until they are gone. Shots stay until there are only clusters left, and all the others are always useful.
fn fade_lines(
    overview: Res<MapOverview>,
    mut configurations: ResMut<GizmoConfigStore>,
    mut original_widths: Local<HashMap<TypeId, f32>>,
) {
    if !overview.is_changed() && !original_widths.is_empty() {
        return;
    }
    let details = gizmos::groups_with_details();
    for (id, configuration, _) in configurations.iter_mut() {
        let width = *(original_widths.entry(*id)).or_insert(configuration.line.width);
        let hidden = if details.contains(id) {
            overview.visibility()
        } else {
            configuration.render_layers = all_layers();
            if *id == gizmos::group_of_shots() {
                overview.visibility_of_clusters()
            } else {
                0.0
            }
        };
        configuration.line.width = width * (1.0 - hidden);
        configuration.enabled = hidden < 1.0;
    }
}
