use crate::gizmos::colony_gizmos::ColonyGizmoPlugin;
use crate::gizmos::combat_gizmos::CombatGizmoPlugin;
pub use crate::gizmos::combat_gizmos::color_of_gun;
use crate::gizmos::gate_gizmos::GateGizmoPlugin;
use crate::gizmos::orbit_gizmos::OrbitGizmoPlugin;
use crate::gizmos::sector_gizmos::SectorGizmoPlugin;
pub(crate) use crate::gizmos::sector_gizmos::SectorOutline;
use crate::gizmos::ship_task_gizmos::ShipTaskGizmoPlugin;
use crate::gizmos::tractor_beam_gizmos::TractorBeamGizmoPlugin;
use bevy::prelude::{App, Plugin};
use std::any::TypeId;

mod colony_gizmos;
mod combat_gizmos;
mod gate_gizmos;
mod orbit_gizmos;
mod sector_gizmos;
mod ship_task_gizmos;
mod tractor_beam_gizmos;

/// Everything that belongs to a single ship, station or planet. Nobody would recognize that from far away.
pub(crate) fn groups_with_details() -> [TypeId; 5] {
    [
        TypeId::of::<colony_gizmos::ColonyGizmos>(),
        TypeId::of::<colony_gizmos::FoundingGizmos>(),
        TypeId::of::<combat_gizmos::HealthGizmos>(),
        TypeId::of::<orbit_gizmos::OrbitLineGizmos>(),
        TypeId::of::<tractor_beam_gizmos::TractorBeamGizmos>(),
    ]
}

/// Everyone should notice a fight, so these are still visible in front of the summary of a sector.
pub(crate) fn group_of_shots() -> TypeId {
    TypeId::of::<combat_gizmos::ShotGizmos>()
}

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
