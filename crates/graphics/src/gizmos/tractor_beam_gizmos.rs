use bevy::gizmos::gizmos::Gizmos;
use bevy::prelude::{
    AnyOf, App, AppGizmoBuilder, Entity, GizmoConfigGroup, IntoScheduleConfigs, Or, Plugin, Query,
    Reflect, Srgba, Transform, Update, With, in_state,
};
use common::components::{PulledBy, Ship, Station, StationExtensions, TuggedBy, Wreck};
use common::constants;
use common::states::ApplicationState;
use player_input::EntityIsSelected;

/// Shows which ships and stations are moving a wreck, and how far those of stations reach.
pub struct TractorBeamGizmoPlugin;
impl Plugin for TractorBeamGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<TractorBeamGizmos>().add_systems(
            Update,
            (draw_tractor_beams, draw_range_of_stations).run_if(in_state(ApplicationState::InGame)),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct TractorBeamGizmos;

const BEAM_COLOR: Srgba = Srgba::new(0.6, 0.9, 1.0, 0.5);
const RANGE_COLOR: Srgba = Srgba::new(0.6, 0.9, 1.0, 0.25);

#[allow(clippy::type_complexity)]
fn draw_tractor_beams(
    mut gizmos: Gizmos<TractorBeamGizmos>,
    wrecks: Query<(AnyOf<(&TuggedBy, &PulledBy)>, &Transform), With<Wreck>>,
    sources: Query<&Transform, Or<(With<Ship>, With<Station>)>>,
) {
    for ((tugged_by, pulled_by), wreck) in &wrecks {
        let ship = tugged_by.map(|x| Entity::from(x.ship()));
        let source = ship.or(pulled_by.map(|x| x.station.into()));
        if let Some(source) = source.and_then(|x| sources.get(x).ok()) {
            let [from, to] = [source, wreck].map(|x| x.translation.truncate());
            gizmos.line_2d(from, to, BEAM_COLOR);
        }
    }
}

/// Only for those which are selected, and only if there's a module that needs any wrecks.
#[allow(clippy::type_complexity)]
fn draw_range_of_stations(
    mut gizmos: Gizmos<TractorBeamGizmos>,
    stations: Query<(&StationExtensions, &Transform), (With<Station>, With<EntityIsSelected>)>,
) {
    for (extensions, transform) in &stations {
        if !extensions.recycling_modules.is_empty() {
            let center = transform.translation.truncate();
            let range = constants::TRACTOR_BEAM_RANGE_OF_STATIONS;
            gizmos.circle_2d(center, range, RANGE_COLOR).resolution(64);
        }
    }
}
