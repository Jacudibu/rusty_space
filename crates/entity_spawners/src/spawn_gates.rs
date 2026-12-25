use crate::orbit::create_orbit;
use bevy::prelude::{Bundle, Commands, Name, Query};
use common::components::{
    Gate, GateConnection, InSector, MovingGateConnection, Sector, SectorWithCelestials,
    SelectableEntity, SimulationScale,
};
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::GateIdMap;
use common::types::entity_wrappers::GateEntity;
use common::types::persistent_entity_id::PersistentGateId;
use common::types::sector_position::SectorPosition;
use persistence::data::OrbitSaveData;

#[allow(clippy::too_many_arguments)]
pub fn spawn_gate_pair(
    commands: &mut Commands,
    gate_id_map: &mut GateIdMap,
    sectors: &Query<(&Sector, Option<&SectorWithCelestials>)>,
    from_id: PersistentGateId,
    from_pos: SectorPosition,
    from_orbit: Option<OrbitSaveData>,
    to_id: PersistentGateId,
    to_pos: SectorPosition,
    to_orbit: Option<OrbitSaveData>,
    simulation_time: &SimulationTime,
) {
    let [(from_sector, from_celestial), (to_sector, to_celestial)] = sectors
        .get_many([from_pos.sector.into(), to_pos.sector.into()])
        .unwrap();

    let from_curve = GateConnection::calculate_curve(
        from_pos.local_position + from_sector.offset_from(to_sector),
        to_pos.local_position,
    );
    let to_curve = GateConnection::calculate_curve(
        to_pos.local_position + to_sector.offset_from(from_sector),
        from_pos.local_position,
    );

    // They need to know each other, so both of them have to exist first
    let from_gate = GateEntity::from(commands.spawn_empty().id());
    let to_gate = GateEntity::from(commands.spawn_empty().id());

    gate_id_map.insert(from_id, from_gate);
    commands.entity(from_gate.into()).insert(create_gate(
        Gate::new(from_id, to_gate, from_curve),
        from_pos,
        from_sector,
        to_sector,
    ));
    gate_id_map.insert(to_id, to_gate);
    commands.entity(to_gate.into()).insert(create_gate(
        Gate::new(to_id, from_gate, to_curve),
        to_pos,
        to_sector,
        from_sector,
    ));

    for (gate, position, orbit, celestial) in [
        (from_gate, from_pos, from_orbit, from_celestial),
        (to_gate, to_pos, to_orbit, to_celestial),
    ] {
        if let Some(celestial) = celestial {
            commands.entity(gate.into()).insert(create_orbit(
                orbit,
                position.local_position,
                &celestial.center_mass,
                simulation_time,
            ));
        }
    }

    spawn_gate_connection(
        commands,
        from_gate,
        to_gate,
        from_celestial.is_some() || to_celestial.is_some(),
    );
}

fn spawn_gate_connection(
    commands: &mut Commands,
    from: GateEntity,
    to: GateEntity,
    has_orbital_mechanics: bool,
) {
    let mut entity_commands = commands.spawn(GateConnection { from, to });

    if has_orbital_mechanics {
        entity_commands.insert(MovingGateConnection);
    }
}

fn create_gate(gate: Gate, position: SectorPosition, from: &Sector, to: &Sector) -> impl Bundle {
    (
        Name::new(format!(
            "Gate [{},{}] -> [{},{}]",
            from.coordinate.x, from.coordinate.y, to.coordinate.x, to.coordinate.y
        )),
        gate,
        InSector::<Gate>::new(position.sector),
        SelectableEntity::Gate,
        position,
        SimulationScale::default(),
    )
}
