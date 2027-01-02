use crate::orbit::create_orbit;
use bevy::prelude::{Commands, Name};
use common::components::{EvilGate, Owner, SelectableEntity, SimulationScale};
use common::simulation_time::SimulationTime;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::EvilGateIdMap;
use common::types::entity_wrappers::EvilGateEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use persistence::data::EvilGateSaveData;

/// The position inside of the data is ignored, because its sector has already been found.
pub fn spawn_evil_gate(
    commands: &mut Commands,
    evil_gate_ids: &mut EvilGateIdMap,
    data: &EvilGateSaveData,
    position: SectorPosition,
    center_mass: Option<&CelestialMass>,
    simulation_time: &SimulationTime,
) -> EvilGateEntity {
    let gate = EvilGate::new(data.id, data.settings, data.last_spawn, data.raiders);
    let id = gate.id();
    let mut entity_commands = commands.spawn((
        Name::new("Evil Gate"),
        gate,
        Owner {
            faction_id: data.owner,
        },
        SelectableEntity::EvilGate,
        position,
        SimulationScale::default(),
    ));
    if let Some(center_mass) = center_mass {
        entity_commands.insert(create_orbit(
            data.orbit,
            position.local_position,
            center_mass,
            simulation_time,
        ));
    }

    let entity = entity_commands.id().into();
    evil_gate_ids.insert(id, entity);
    entity
}
