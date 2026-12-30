use crate::MapGenerator;
use crate::clusters::Clusters;
use crate::star_systems::StarSystem;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use common::types::universe_seed::RandomNumbersFor;
use game_data::{
    AsteroidDataId, COPPER_ASTEROID_ID, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID,
    ItemId, METHANE_ITEM_ID,
};
use hexx::Hex;
use persistence::data::{GatePairSaveData, SectorSaveData, UnexploredGateSaveData};
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running, and to build all [T1](game_data::Tier) modules.
const STARTING_ASTEROIDS: [AsteroidDataId; 3] =
    [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID, COPPER_ASTEROID_ID];
/// All of them are part of the same gas giant.
const STARTING_GASES: [ItemId; 2] = [HYDROGEN_ITEM_ID, METHANE_ITEM_ID];

/// The sectors that already exist in a new universe, together with all gates in between. That's the entire first cluster.
///
/// They follow the same rules as the rest of the map, except for the one players start in.
#[derive(Clone, Debug, PartialEq)]
pub struct StartingArea {
    /// Everything players need is in here: a star, a gas giant and an asteroid belt. As usual, that's the largest sector of
    /// its cluster.
    pub home: Hex,
    /// All of them, including those without anything special.
    sectors: Vec<Hex>,
}

/// Everything that's required to start a new universe, except for whatever has been built by somebody.
pub struct StartingMap {
    pub sectors: Vec<SectorSaveData>,
    pub gate_pairs: Vec<GatePairSaveData>,
    pub unexplored_gates: Vec<UnexploredGateSaveData>,
}

impl StartingArea {
    pub(crate) fn new(clusters: &Clusters) -> Self {
        Self {
            home: Hex::ZERO,
            sectors: clusters.sectors_around(Hex::ZERO),
        }
    }

    pub fn sectors(&self) -> &[Hex] {
        &self.sectors
    }
}

impl MapGenerator<'_> {
    pub fn starting_area(&self) -> &StartingArea {
        &self.starting_area
    }

    /// Contains all [STARTING_ASTEROIDS] and [STARTING_GASES].
    pub(crate) fn plan_home(&self, rng: &mut ChaCha8Rng) -> StarSystem {
        let home = self.starting_area().home;
        let mut belt_rng = (self.seed).for_sector(home, RandomNumbersFor::AsteroidBelts);
        let belt = self.create_asteroid_belt(home, STARTING_ASTEROIDS.to_vec(), &mut belt_rng);
        StarSystem::for_start(rng, &STARTING_GASES, self.size_of(home), belt)
    }

    /// Creates the map of a new universe, in which this faction already owns the one with its stations.
    pub fn create_start(
        &self,
        owner: PersistentFactionId,
        ids: &mut NextPersistentIds,
    ) -> StartingMap {
        let area = self.starting_area();
        let sectors = &area.sectors;
        let mut result = StartingMap {
            sectors: Vec::new(),
            gate_pairs: Vec::new(),
            unexplored_gates: Vec::new(),
        };

        for (i, sector) in sectors.iter().enumerate() {
            let mut builder = self.create_builder(*sector, SimulationTimestamp::MIN, ids);
            if area.home == *sector {
                builder.with_owner(owner);
            }
            result.sectors.push(builder.build());

            for gate in self.gates_of(*sector) {
                let neighbor = gate.leads_to;
                if !sectors.contains(&neighbor) {
                    result.unexplored_gates.push(UnexploredGateSaveData {
                        gate: gate.closed(ids, self.settings),
                        leads_to: neighbor,
                        leads_to_name: self.name_of(neighbor),
                        leads_to_position: self.position_of(neighbor),
                    });
                } else if !sectors[..i].contains(&neighbor) {
                    result.gate_pairs.push(GatePairSaveData {
                        from: gate.open(ids),
                        to: self.gate(neighbor, *sector).open(ids),
                    });
                }
            }
        }
        result
    }
}
