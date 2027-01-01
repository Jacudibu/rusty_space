use bevy::gizmos::gizmos::Gizmos;
use bevy::prelude::{
    App, AppGizmoBuilder, GizmoConfigGroup, IntoScheduleConfigs, Plugin, Query, Reflect, Srgba,
    Transform, Update, With, in_state,
};
use common::components::{Ship, TuggedBy};
use common::states::ApplicationState;

/// Shows which ship is tugging a wreck.
pub struct TractorBeamGizmoPlugin;
impl Plugin for TractorBeamGizmoPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<TractorBeamGizmos>().add_systems(
            Update,
            draw_tractor_beams.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct TractorBeamGizmos;

const BEAM_COLOR: Srgba = Srgba::new(0.6, 0.9, 1.0, 0.5);

fn draw_tractor_beams(
    mut gizmos: Gizmos<TractorBeamGizmos>,
    wrecks: Query<(&TuggedBy, &Transform)>,
    ships: Query<&Transform, With<Ship>>,
) {
    for (tugged_by, wreck) in &wrecks {
        if let Ok(ship) = ships.get(tugged_by.ship().into()) {
            let [from, to] = [ship, wreck].map(|x| x.translation.truncate());
            gizmos.line_2d(from, to, BEAM_COLOR);
        }
    }
}
