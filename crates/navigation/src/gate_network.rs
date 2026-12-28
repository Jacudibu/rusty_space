use bevy::ecs::system::SystemParam;
use bevy::prelude::{Has, Query, Vec2};
use common::components::{ClosedGate, Gate, GateExit, Sector, SectorContents};
use common::types::entity_wrappers::{GateEntity, SectorEntity};
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentGateId};
use common::types::sector_position::SectorPosition;

#[derive(Eq, PartialEq, Hash, Copy, Clone)]
pub struct GatePair {
    /// The gate ships need to fly to
    pub from: GateEntity,

    /// The gate they are going to leave through
    pub to: GateEntity,
}

/// A gate, and the sector it leads to.
pub(crate) struct Connection {
    /// Entities are different every time a universe is loaded, so they can't be used to choose between equally good gates.
    pub id: PersistentGateId,
    pub gate_pair: GatePair,
    pub exit_sector: SectorEntity,
}

/// Knows which sectors are connected with each other.
#[derive(SystemParam)]
pub struct GateNetwork<'w, 's> {
    sectors: Query<'w, 's, (&'static Sector, Option<&'static SectorContents<Gate>>)>,
    #[allow(clippy::type_complexity)]
    gates: Query<
        'w,
        's,
        (
            &'static Gate,
            &'static GateExit,
            &'static SectorPosition,
            Has<ClosedGate>,
        ),
    >,
}

impl GateNetwork<'_, '_> {
    pub(crate) fn sector(&self, sector: SectorEntity) -> Option<&Sector> {
        self.sectors.get(sector.into()).ok().map(|(x, _)| x)
    }

    /// The local position of the gate within its sector.
    pub(crate) fn position(&self, gate: GateEntity) -> Option<Vec2> {
        let (_, _, position, _) = self.gates.get(gate.into()).ok()?;
        Some(position.local_position)
    }

    /// Returns all open gates inside the sector. There might be more than one which leads to the same neighbor.
    ///
    /// The order is different on every machine.
    pub(crate) fn connections(&self, sector: SectorEntity) -> impl Iterator<Item = Connection> {
        self.sectors
            .get(sector.into())
            .ok()
            .and_then(|(_, gates)| gates)
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|entity| {
                let (gate, exit, _, is_closed) = self.gates.get(entity.into()).ok()?;
                if is_closed {
                    return None;
                }
                let (_, _, exit_position, _) = self.gates.get(exit.gate().into()).ok()?;
                Some(Connection {
                    id: gate.id(),
                    gate_pair: GatePair {
                        from: entity,
                        to: exit.gate(),
                    },
                    exit_sector: exit_position.sector,
                })
            })
    }
}
