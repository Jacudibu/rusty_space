use crate::MapGenerator;
use crate::clusters::Clusters;
use crate::sectors::{ASTEROIDS_PER_FIELD, SectorKind, SectorPlan};
use crate::star_systems::StarSystem;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use game_data::{AsteroidDataId, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID, ItemId};
use hexx::Hex;
use persistence::data::{GatePairSaveData, SectorSaveData, UnexploredGateSaveData};
use rand::prelude::IndexedRandom;
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running.
const STARTING_ASTEROIDS: [AsteroidDataId; 2] = [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID];
const STARTING_GAS: ItemId = HYDROGEN_ITEM_ID;

/// The sectors that already exist in a new universe. The gates that are required to get to all of them are already open,
/// all the others are closed.
///
/// They follow the same rules as the rest of the map, except that they always provide the same resources.
#[derive(Clone, Debug, PartialEq)]
pub struct StartingArea {
    /// There's nothing but space for stations in here.
    pub home: Hex,
    /// Has a gas giant, and one of the gates in the first sector leads there.
    pub star_system: Hex,
    asteroid_fields: [Hex; STARTING_ASTEROIDS.len()],
    open_gates: Vec<(Hex, Hex)>,
}

/// Everything that's required to start a new universe, except for whatever has been built by somebody.
pub struct StartingMap {
    pub sectors: Vec<SectorSaveData>,
    pub gate_pairs: Vec<GatePairSaveData>,
    pub unexplored_gates: Vec<UnexploredGateSaveData>,
}

impl StartingArea {
    pub(crate) fn new(clusters: &Clusters, rng: &mut ChaCha8Rng) -> Self {
        let mut sectors = vec![Hex::ZERO];
        let mut open_gates = Vec::new();
        let mut add_sector = || {
            let way = choose_new_way(clusters, &sectors, rng);
            let way = way.expect("The map has no end");
            open_gates.push(way);
            sectors.push(way.1);
            way.1
        };

        Self {
            home: Hex::ZERO,
            star_system: add_sector(),
            asteroid_fields: STARTING_ASTEROIDS.map(|_| add_sector()),
            open_gates,
        }
    }

    /// All of them, starting with [Self::home].
    pub fn sectors(&self) -> Vec<Hex> {
        let mut result = vec![self.home, self.star_system];
        result.extend(self.asteroid_fields);
        result
    }

    /// Returns None for all other sectors.
    pub(crate) fn kind_of(&self, sector: Hex) -> Option<SectorKind> {
        if sector == self.home {
            Some(SectorKind::Empty)
        } else if sector == self.star_system {
            Some(SectorKind::StarSystem)
        } else if self.asteroid_fields.contains(&sector) {
            Some(SectorKind::AsteroidField)
        } else {
            None
        }
    }

    /// Whether there's an open gate between them, no matter in which direction.
    pub fn is_connected(&self, from: Hex, to: Hex) -> bool {
        self.open_gates.contains(&(from, to)) || self.open_gates.contains(&(to, from))
    }
}

/// Chooses one of the gates that lead from these sectors to another one that isn't a part of them yet.
fn choose_new_way(
    clusters: &Clusters,
    sectors: &[Hex],
    rng: &mut ChaCha8Rng,
) -> Option<(Hex, Hex)> {
    let mut ways = Vec::new();
    for from in sectors {
        let new_sectors = clusters.required_connections(*from).into_iter();
        let new_sectors = new_sectors.filter(|x| !sectors.contains(x));
        ways.extend(new_sectors.map(|to| (*from, to)));
    }
    ways.choose(rng).copied()
}

impl MapGenerator<'_> {
    pub fn starting_area(&self) -> &StartingArea {
        &self.starting_area
    }

    /// Returns None for all other sectors.
    pub(crate) fn plan_starting_area(
        &self,
        sector: Hex,
        rng: &mut ChaCha8Rng,
    ) -> Option<SectorPlan> {
        let area = self.starting_area();
        Some(match area.kind_of(sector)? {
            SectorKind::Empty => SectorPlan::Empty,
            SectorKind::StarSystem => {
                let gates = self.gates_of(sector);
                let size = self.size_of(sector);
                SectorPlan::StarSystem(StarSystem::for_start(rng, STARTING_GAS, &gates, size))
            }
            SectorKind::AsteroidField => {
                let index = area.asteroid_fields.iter().position(|x| *x == sector)?;
                let amounts = vec![(STARTING_ASTEROIDS[index], *ASTEROIDS_PER_FIELD.end())];
                SectorPlan::AsteroidField(self.create_field(rng, amounts, self.size_of(sector)))
            }
        })
    }

    /// Creates the map of a new universe, in which this faction already owns the sectors with space for stations.
    pub fn create_start(
        &self,
        owner: PersistentFactionId,
        ids: &mut NextPersistentIds,
    ) -> StartingMap {
        let area = self.starting_area();
        let sectors = area.sectors();
        let mut result = StartingMap {
            sectors: Vec::new(),
            gate_pairs: Vec::new(),
            unexplored_gates: Vec::new(),
        };

        for (i, sector) in sectors.iter().enumerate() {
            let mut builder = self.create_builder(*sector, SimulationTimestamp::MIN, ids);
            if [area.home, area.star_system].contains(sector) {
                builder.with_owner(owner);
            }
            result.sectors.push(builder.build());

            for gate in self.gates_of(*sector) {
                let neighbor = gate.leads_to;
                if !sectors.contains(&neighbor) {
                    result.unexplored_gates.push(UnexploredGateSaveData {
                        gate: gate.closed(ids, self.settings),
                        leads_to: neighbor,
                        leads_to_position: self.position_of(neighbor),
                    });
                } else if !sectors[..i].contains(&neighbor) {
                    let [from, to] = [gate, self.gate(neighbor, *sector)].map(|x| {
                        if area.is_connected(*sector, neighbor) {
                            x.open(ids)
                        } else {
                            x.closed(ids, self.settings)
                        }
                    });
                    result.gate_pairs.push(GatePairSaveData { from, to });
                }
            }
        }
        result
    }
}
