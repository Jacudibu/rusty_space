use crate::MapGenerator;
use crate::clusters::Clusters;
use crate::sectors::{ASTEROIDS_PER_FIELD, SectorKind, SectorPlan};
use crate::star_systems::StarSystem;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use game_data::{
    AsteroidDataId, COPPER_ASTEROID_ID, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID,
    ItemId, METHANE_ITEM_ID,
};
use hexx::Hex;
use persistence::data::{GatePairSaveData, SectorSaveData, UnexploredGateSaveData};
use rand::prelude::IndexedRandom;
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running, and to build all [T1](game_data::Tier) modules.
const STARTING_ASTEROIDS: [AsteroidDataId; 3] =
    [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID, COPPER_ASTEROID_ID];
/// All of them are part of the same gas giant.
const STARTING_GASES: [ItemId; 2] = [HYDROGEN_ITEM_ID, METHANE_ITEM_ID];
/// The first one, one with a star, and the ones with asteroids.
pub(crate) const SECTORS_TO_START_WITH: usize = 2 + STARTING_ASTEROIDS.len();

/// The sectors that already exist in a new universe, together with all gates in between.
///
/// That's the entire first cluster. If clusters are too small to have everything players need, some of the next ones are
/// open as well.
///
/// They follow the same rules as the rest of the map, except that some of them always provide the same resources.
#[derive(Clone, Debug, PartialEq)]
pub struct StartingArea {
    /// There's nothing but space for stations in here.
    pub home: Hex,
    /// Has a gas giant, and one of the gates in the first sector leads there.
    pub star_system: Hex,
    asteroid_fields: [Hex; STARTING_ASTEROIDS.len()],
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
    pub(crate) fn new(clusters: &Clusters, rng: &mut ChaCha8Rng) -> Self {
        let mut special_sectors = vec![Hex::ZERO];
        let mut sectors = clusters.sectors_around(Hex::ZERO);
        let mut add_sector = || {
            let sector = choose_next_sector(clusters, &special_sectors, &sectors, rng);
            let sector = sector.expect("The map has no end");
            if !sectors.contains(&sector) {
                sectors.extend(clusters.sectors_around(sector));
            }
            special_sectors.push(sector);
            sector
        };

        Self {
            home: Hex::ZERO,
            star_system: add_sector(),
            asteroid_fields: STARTING_ASTEROIDS.map(|_| add_sector()),
            sectors,
        }
    }

    pub fn sectors(&self) -> &[Hex] {
        &self.sectors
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
}

/// Follows one of the gates that lead from the special sectors to any other one. Only leaves the ones that are already open
/// if there's nothing left in there.
fn choose_next_sector(
    clusters: &Clusters,
    special_sectors: &[Hex],
    open_sectors: &[Hex],
    rng: &mut ChaCha8Rng,
) -> Option<Hex> {
    let next_sectors = special_sectors.iter();
    let next_sectors = next_sectors.flat_map(|x| clusters.required_connections(*x));
    let next_sectors = next_sectors.filter(|x| !special_sectors.contains(x));
    let (open, closed): (Vec<_>, Vec<_>) = next_sectors.partition(|x| open_sectors.contains(x));
    let next_sectors = if open.is_empty() { closed } else { open };
    next_sectors.choose(rng).copied()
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
                SectorPlan::StarSystem(StarSystem::for_start(rng, &STARTING_GASES, &gates, size))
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
        let sectors = &area.sectors;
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
