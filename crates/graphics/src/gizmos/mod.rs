use crate::gizmos::colony_gizmos::ColonyGizmoPlugin;
use crate::gizmos::combat_gizmos::CombatGizmoPlugin;
pub use crate::gizmos::combat_gizmos::color_of_gun;
use crate::gizmos::gate_gizmos::GateGizmoPlugin;
use crate::gizmos::orbit_gizmos::OrbitGizmoPlugin;
use crate::gizmos::sector_gizmos::SectorGizmoPlugin;
use crate::gizmos::ship_task_gizmos::ShipTaskGizmoPlugin;
use crate::gizmos::tractor_beam_gizmos::TractorBeamGizmoPlugin;
use bevy::prelude::{App, Plugin};

mod colony_gizmos;
mod combat_gizmos;
mod gate_gizmos;
mod orbit_gizmos;
mod sector_gizmos;
mod ship_task_gizmos;
mod tractor_beam_gizmos;

pub struct GizmoPlugin;
impl Plugin for GizmoPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ColonyGizmoPlugin,
            CombatGizmoPlugin,
            GateGizmoPlugin,
            OrbitGizmoPlugin,
            SectorGizmoPlugin,
            ShipTaskGizmoPlugin,
            TractorBeamGizmoPlugin,
        ));
    }
}
