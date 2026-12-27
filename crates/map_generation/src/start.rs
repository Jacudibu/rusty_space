use crate::MapGenerator;
use crate::sectors::{ASTEROIDS_PER_FIELD, SectorPlan};
use crate::star_systems::StarSystem;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use game_data::{AsteroidDataId, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID, ItemId};
use hexx::Hex;
use persistence::data::{GatePairSaveData, SectorSaveData, UnexploredGateSaveData};
use rand::prelude::IndexedRandom;
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running.
const STARTING_ASTEROIDS: [AsteroidDataId; 2] = [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID];
const STARTING_GAS: ItemId = HYDROGEN_ITEM_ID;

/// The sectors that already exist in a new universe, each of which has a gate that leads closer to the first one.
/// These gates are already open, all the others are closed.
///
/// Where they are is random, but they always provide the same resources.
#[derive(Clone, Debug, PartialEq)]
pub struct StartingArea {
    /// There's nothing but space for stations in here.
    pub home: Hex,
    /// Has a gas giant, and is always right next to the first sector.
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
    pub(crate) fn of(seed: &UniverseSeed) -> Self {
        let mut rng = seed.for_sector(Hex::ZERO, RandomNumbersFor::Start);
        let mut sectors = vec![Hex::ZERO];
        let mut open_gates = Vec::new();
        let mut add_sector = || {
            let mut ways = Vec::new();
            for from in &sectors {
                let neighbors = from.all_neighbors().into_iter();
                let new_neighbors = neighbors.filter(|x| !sectors.contains(x));
                ways.extend(new_neighbors.map(|to| (*from, to)));
            }
            let way = *ways.choose(&mut rng).expect("The map has no end");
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

    /// Whether there's an open gate between them, no matter in which direction.
    pub fn is_connected(&self, from: Hex, to: Hex) -> bool {
        self.open_gates.contains(&(from, to)) || self.open_gates.contains(&(to, from))
    }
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
        if sector == area.home {
            return Some(SectorPlan::Empty);
        }
        if sector == area.star_system {
            let system = StarSystem::for_start(rng, STARTING_GAS);
            return Some(SectorPlan::StarSystem(system));
        }
        let index = area.asteroid_fields.iter().position(|x| *x == sector)?;
        let amounts = vec![(STARTING_ASTEROIDS[index], *ASTEROIDS_PER_FIELD.end())];
        let field = self.create_field(rng, amounts);
        Some(SectorPlan::AsteroidField(field))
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
